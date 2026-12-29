//! Find other Ledgera devices on the local network (UDP multicast), the way
//! LocalSend does: each device announces itself to a multicast group, and
//! devices that hear an announcement answer with their own. Announcements
//! carry no ledger data, only how to reach the device, a short group hint
//! (so devices of other people are never contacted) and whether the device
//! currently accepts pairing.

use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::P2pResult;
use crate::ErrorCode;

pub const MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 76, 67);
pub const MULTICAST_PORT: u16 = 53318;
const APP_TAG: &str = "ledgera-sync";
const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(30);
/// How often the list of network interfaces is read again (Wi-Fi switched,
/// VPN or a virtual machine adapter came up).
const INTERFACE_REFRESH: Duration = Duration::from_secs(30);

/// IPv4 addresses of the interfaces that are up, loopback left out.
fn local_ipv4() -> Vec<Ipv4Addr> {
    let mut found: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|interface| !interface.is_loopback() && interface.is_oper_up())
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// The multicast group joined on every interface, and one sending socket per
/// interface. A single socket joins and sends on the interface of the default
/// route only, which on a laptop with VirtualBox, Hyper-V or a VPN is often
/// not the Wi-Fi the other devices are on.
struct Interfaces {
    joined: HashSet<Ipv4Addr>,
    senders: Vec<UdpSocket>,
}

impl Interfaces {
    fn refresh(&mut self, listener: &UdpSocket) {
        let current = local_ipv4();
        for ip in &current {
            if !self.joined.contains(ip) && listener.join_multicast_v4(&MULTICAST_GROUP, ip).is_ok()
            {
                self.joined.insert(*ip);
            }
        }
        // Interfaces that went away leave on their own; forget them so a
        // returning one is joined again.
        self.joined.retain(|ip| current.contains(ip));
        self.senders = current.iter().filter_map(|ip| sender(*ip).ok()).collect();
    }
}

fn sender(ip: Ipv4Addr) -> std::io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.bind(&SockAddr::from(SocketAddrV4::new(ip, 0)))?;
    socket.set_multicast_if_v4(&ip)?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_multicast_loop_v4(true)?;
    Ok(socket.into())
}

fn lock(interfaces: &Mutex<Interfaces>) -> MutexGuard<'_, Interfaces> {
    interfaces
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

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
    /// Can be asked to connect by one tap (`super::ask`); not signed, so that
    /// builds before it still accept the signature.
    #[serde(default)]
    pub asks: bool,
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
            asks: true,
            reply: false,
            head: 0,
            ts: 0,
            sig: String::new(),
        }
    }

    /// The fields the group signature covers: everything but `asks`,
    /// `reply` and `sig`.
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
    interfaces: Arc<Mutex<Interfaces>>,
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
            .map_err(|error| {
                ErrorCode::NoDiscovery.because(format!("discovery port {port} is busy: {error}"))
            })?;
        let socket: UdpSocket = socket.into();
        // The default interface, as before, plus every other one.
        let default_joined = socket.join_multicast_v4(&MULTICAST_GROUP, &Ipv4Addr::UNSPECIFIED);
        let mut interfaces = Interfaces {
            joined: HashSet::new(),
            senders: Vec::new(),
        };
        interfaces.refresh(&socket);
        if let Err(error) = default_joined
            && interfaces.joined.is_empty()
            // A phone without a network yet: joined as soon as there is one.
            && !local_ipv4().is_empty()
        {
            return Err(ErrorCode::NoDiscovery
                .because(format!("multicast is unavailable on this network: {error}")));
        }
        let interfaces = Arc::new(Mutex::new(interfaces));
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
        let listen_interfaces = Arc::clone(&interfaces);
        threads.push(
            thread::Builder::new()
                .name("ledgera-discovery-listen".into())
                .spawn(move || {
                    listen(
                        &listen_socket,
                        &listen_interfaces,
                        target,
                        &listen_describe,
                        &on_peer,
                        &listen_stop,
                    );
                })
                .map_err(|error| error.to_string())?,
        );

        let announce_socket = socket.try_clone().map_err(|error| error.to_string())?;
        let announce_stop = Arc::clone(&stop);
        let announce_describe = Arc::clone(&describe);
        let announce_interfaces = Arc::clone(&interfaces);
        threads.push(
            thread::Builder::new()
                .name("ledgera-discovery-announce".into())
                .spawn(move || {
                    let mut last = None::<Instant>;
                    let mut refreshed = Instant::now();
                    while !announce_stop.load(Ordering::SeqCst) {
                        if refreshed.elapsed() >= INTERFACE_REFRESH {
                            lock(&announce_interfaces).refresh(&announce_socket);
                            refreshed = Instant::now();
                        }
                        if last.is_none_or(|at| at.elapsed() >= ANNOUNCE_INTERVAL) {
                            send(
                                &announce_socket,
                                &announce_interfaces,
                                target,
                                &announce_describe(),
                                false,
                            );
                            last = Some(Instant::now());
                        }
                        thread::sleep(Duration::from_millis(250));
                    }
                })
                .map_err(|error| error.to_string())?,
        );
        Ok(Self {
            socket,
            interfaces,
            target,
            describe,
            stop,
            threads,
        })
    }

    /// Announce right away (after pairing opens, or on "Sync now").
    pub fn announce(&self) {
        send(
            &self.socket,
            &self.interfaces,
            self.target,
            &(self.describe)(),
            false,
        );
    }

    /// The device may be on another network than a moment ago.
    pub fn wake(&self) {
        lock(&self.interfaces).refresh(&self.socket);
        self.announce();
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

/// Sends on every interface; on the default one when none is known.
fn send(
    socket: &UdpSocket,
    interfaces: &Mutex<Interfaces>,
    target: SocketAddrV4,
    me: &Announcement,
    reply: bool,
) {
    let message = Announcement {
        reply,
        ..me.clone()
    };
    let raw = serde_json::to_vec(&message).unwrap_or_default();
    let interfaces = lock(interfaces);
    let sent = interfaces
        .senders
        .iter()
        .filter(|sender| sender.send_to(&raw, target).is_ok())
        .count();
    if sent == 0 {
        let _ = socket.send_to(&raw, target);
    }
}

fn listen(
    socket: &UdpSocket,
    interfaces: &Mutex<Interfaces>,
    target: SocketAddrV4,
    describe: &Describe,
    on_peer: &OnPeer,
    stop: &AtomicBool,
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
            send(socket, interfaces, target, &me, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn heard(raw: &[u8]) -> Option<Announcement> {
        Announcement::decode(raw)
    }

    #[test]
    fn only_ledgera_announcements_with_a_port_are_read() {
        let me = Announcement::new("dev-1", "Laptop", 53319, "hint", true).with_head(7);
        let raw = serde_json::to_vec(&me).unwrap();
        assert_eq!(heard(&raw), Some(me));
        assert_eq!(heard(b"not json"), None);
        assert_eq!(
            heard(
                br#"{"app":"localsend","v":1,"device_id":"x","name":"x","port":53317,"group":""}"#
            ),
            None
        );
        assert_eq!(
            heard(
                br#"{"app":"ledgera-sync","v":1,"device_id":"x","name":"x","port":0,"group":""}"#
            ),
            None
        );
        // An older build without head, ts or signature, and a newer one with
        // fields this build does not know, are still heard.
        let old = heard(
            br#"{"app":"ledgera-sync","v":1,"device_id":"x","name":"x","port":1,"group":"","later":true}"#,
        )
        .unwrap();
        assert_eq!((old.head, old.ts, old.sig.as_str()), (0, 0, ""));
    }

    #[test]
    fn the_signature_covers_everything_but_the_reply_flag() {
        let base = Announcement::new("dev-1", "Laptop", 53319, "hint", false);
        let text = base.signed_text();
        let reply = Announcement {
            reply: true,
            sig: "x".to_owned(),
            ..base.clone()
        };
        assert_eq!(reply.signed_text(), text);
        for changed in [
            Announcement {
                name: "Desktop".to_owned(),
                ..base.clone()
            },
            Announcement {
                port: 1,
                ..base.clone()
            },
            Announcement {
                pairing: true,
                ..base.clone()
            },
            base.clone().with_head(1),
            Announcement {
                ts: 1,
                ..base.clone()
            },
        ] {
            assert_ne!(changed.signed_text(), text, "{changed:?}");
        }
    }

    #[test]
    fn local_addresses_leave_out_loopback() {
        let found = local_ipv4();
        assert!(found.iter().all(|ip| !ip.is_loopback()));
        let mut sorted = found.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(found, sorted);
    }

    /// The listener hands every foreign announcement over, ignores its own,
    /// answers announcements (not replies) and answers at most once a second.
    #[test]
    fn the_listener_answers_others_and_ignores_itself() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let replies = UdpSocket::bind("127.0.0.1:0").unwrap();
        replies
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let target = match replies.local_addr().unwrap() {
            std::net::SocketAddr::V4(address) => address,
            std::net::SocketAddr::V6(_) => unreachable!(),
        };
        let to = listener.local_addr().unwrap();
        // No sending sockets: replies go out through the listener itself.
        let interfaces = Arc::new(Mutex::new(Interfaces {
            joined: HashSet::new(),
            senders: Vec::new(),
        }));
        let me = Announcement::new("me", "Laptop", 53319, "", false);
        let describe: Describe = Arc::new(move || me.clone());
        let (heard_tx, heard_rx) = mpsc::channel();
        let on_peer: OnPeer = Arc::new(move |announcement, ip| {
            let _ = heard_tx.send((announcement.device_id, ip));
        });
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let (interfaces, stop) = (Arc::clone(&interfaces), Arc::clone(&stop));
            thread::spawn(move || {
                listen(&listener, &interfaces, target, &describe, &on_peer, &stop)
            })
        };
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let send = |announcement: &Announcement| {
            sender
                .send_to(&serde_json::to_vec(announcement).unwrap(), to)
                .unwrap();
        };
        let mut buffer = [0_u8; 4096];

        send(&Announcement::new("me", "Laptop", 53319, "", false));
        send(&Announcement::new("peer", "Desktop", 53319, "", false));
        let (device, ip) = heard_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!((device.as_str(), ip.as_str()), ("peer", "127.0.0.1"));
        let (size, _) = replies.recv_from(&mut buffer).unwrap();
        let reply = Announcement::decode(&buffer[..size]).unwrap();
        assert_eq!(reply.device_id, "me");
        assert!(reply.reply);

        // A reply is heard but not answered; a second announcement within the
        // second is heard and not answered either.
        send(&Announcement {
            reply: true,
            ..Announcement::new("peer", "Desktop", 53319, "", false)
        });
        send(&Announcement::new("third", "Phone", 53319, "", false));
        assert_eq!(
            heard_rx.recv_timeout(Duration::from_secs(2)).unwrap().0,
            "peer"
        );
        assert_eq!(
            heard_rx.recv_timeout(Duration::from_secs(2)).unwrap().0,
            "third"
        );
        assert!(replies.recv_from(&mut buffer).is_err());
        // Its own announcement never reached the callback.
        assert!(heard_rx.try_recv().is_err());

        stop.store(true, Ordering::SeqCst);
        worker.join().unwrap();
    }
}
