//! Find other Ledgera devices on the local network (UDP multicast), the way
//! LocalSend does: each device announces itself to a multicast group, and
//! devices that hear an announcement answer with their own. Announcements
//! carry no ledger data, only how to reach the device, a short group hint
//! (so devices of other people are never contacted) and whether the device
//! currently accepts pairing.

use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::P2pResult;

pub const MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 76, 67);
pub const MULTICAST_PORT: u16 = 53318;
const APP_TAG: &str = "ledgera-sync";
const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Announcement {
    pub app: String,
    pub v: i64,
    pub device_id: String,
    pub name: String,
    pub port: u16,
    /// Group hint, empty while the device is not paired with anyone.
    pub group: String,
    #[serde(default)]
    pub pairing: bool,
    #[serde(default)]
    pub reply: bool,
    /// Head of the sender's change journal (its last `lseq`). A peer pulls on
    /// an announcement only when this grew; 0 means a build that does not send it.
    #[serde(default)]
    pub head: i64,
    /// When the announcement was made (Unix ms); signed, so a captured
    /// announcement cannot be replayed later.
    #[serde(default)]
    pub ts: i64,
    /// HMAC of [`Announcement::signed_text`] with the group's auth key; empty
    /// while the device is not paired (and from builds before signing).
    #[serde(default)]
    pub sig: String,
}

impl Announcement {
    pub fn new(device_id: &str, name: &str, port: u16, group: &str, pairing: bool) -> Self {
        Self {
            app: APP_TAG.to_owned(),
            v: 1,
            device_id: device_id.to_owned(),
            name: name.to_owned(),
            port,
            group: group.to_owned(),
            pairing,
            reply: false,
            head: 0,
            ts: 0,
            sig: String::new(),
        }
    }

    /// The fields the group signature covers: everything but `reply` and `sig`.
    pub fn signed_text(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
            self.v,
            self.device_id,
            self.name,
            self.port,
            self.group,
            self.pairing,
            self.head,
            self.ts
        )
    }

    pub fn with_head(mut self, head: i64) -> Self {
        self.head = head;
        self
    }

    pub fn decode(raw: &[u8]) -> Option<Self> {
        let announcement: Self = serde_json::from_slice(raw).ok()?;
        (announcement.app == APP_TAG && announcement.port != 0).then_some(announcement)
    }
}

/// Provides the current announcement (pairing state and group change at runtime).
pub type Describe = Arc<dyn Fn() -> Announcement + Send + Sync>;
/// Called from the listener thread with every foreign announcement and its sender IP.
pub type OnPeer = Arc<dyn Fn(Announcement, String) + Send + Sync>;

pub struct Discovery {
    socket: UdpSocket,
    target: SocketAddrV4,
    describe: Describe,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Discovery {
    pub fn start(port: u16, describe: Describe, on_peer: OnPeer) -> P2pResult<Self> {
        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
            .map_err(|error| error.to_string())?;
        socket
            .set_reuse_address(true)
            .map_err(|error| error.to_string())?;
        #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
        let _ = socket.set_reuse_port(true);
        socket
            .bind(&SockAddr::from(SocketAddrV4::new(
                Ipv4Addr::UNSPECIFIED,
                port,
            )))
            .map_err(|error| format!("discovery port {port} is busy: {error}"))?;
        let socket: UdpSocket = socket.into();
        socket
            .join_multicast_v4(&MULTICAST_GROUP, &Ipv4Addr::UNSPECIFIED)
            .map_err(|error| format!("multicast is unavailable on this network: {error}"))?;
        socket
            .set_multicast_ttl_v4(1)
            .and_then(|()| socket.set_multicast_loop_v4(true))
            .and_then(|()| socket.set_read_timeout(Some(Duration::from_millis(500))))
            .map_err(|error| error.to_string())?;
        let target = SocketAddrV4::new(MULTICAST_GROUP, port);
        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();

        let listen_socket = socket.try_clone().map_err(|error| error.to_string())?;
        let listen_stop = Arc::clone(&stop);
        let listen_describe = Arc::clone(&describe);
        threads.push(
            thread::Builder::new()
                .name("ledgera-discovery-listen".into())
                .spawn(move || {
                    listen(listen_socket, target, listen_describe, on_peer, listen_stop);
                })
                .map_err(|error| error.to_string())?,
        );

        let announce_socket = socket.try_clone().map_err(|error| error.to_string())?;
        let announce_stop = Arc::clone(&stop);
        let announce_describe = Arc::clone(&describe);
        threads.push(
            thread::Builder::new()
                .name("ledgera-discovery-announce".into())
                .spawn(move || {
                    let mut last = None::<Instant>;
                    while !announce_stop.load(Ordering::SeqCst) {
                        if last.is_none_or(|at| at.elapsed() >= ANNOUNCE_INTERVAL) {
                            let _ = send(&announce_socket, target, &announce_describe(), false);
                            last = Some(Instant::now());
                        }
                        thread::sleep(Duration::from_millis(250));
                    }
                })
                .map_err(|error| error.to_string())?,
        );
        Ok(Self {
            socket,
            target,
            describe,
            stop,
            threads,
        })
    }

    /// Announce right away (after pairing opens, or on "Sync now").
    pub fn announce(&self) {
        let _ = send(&self.socket, self.target, &(self.describe)(), false);
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

fn send(
    socket: &UdpSocket,
    target: SocketAddrV4,
    me: &Announcement,
    reply: bool,
) -> std::io::Result<()> {
    let message = Announcement {
        reply,
        ..me.clone()
    };
    let raw = serde_json::to_vec(&message).unwrap_or_default();
    socket.send_to(&raw, target).map(|_| ())
}

fn listen(
    socket: UdpSocket,
    target: SocketAddrV4,
    describe: Describe,
    on_peer: OnPeer,
    stop: Arc<AtomicBool>,
) {
    let mut buffer = [0_u8; 4096];
    let mut last_reply = None::<Instant>;
    while !stop.load(Ordering::SeqCst) {
        let Ok((size, from)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        let Some(other) = Announcement::decode(&buffer[..size]) else {
            continue;
        };
        let me = describe();
        if other.device_id == me.device_id {
            continue;
        }
        let replied = other.reply;
        on_peer(other, from.ip().to_string());
        if !replied && last_reply.is_none_or(|at: Instant| at.elapsed() > Duration::from_secs(1)) {
            last_reply = Some(Instant::now());
            let _ = send(&socket, target, &me, true);
        }
    }
}
