//! Ledgera sync engine.
//!
//! Peer-to-peer local-network sync (protocol v1) lives in [`p2p`]; Kotlin uses it
//! through `kotlin_ffi`. The alpha TCP daemon that used to sit at the crate root
//! (unauthenticated JSON over TCP, exposed to Python as `sync_start_daemon` and
//! friends) was removed: the Tkinter app never started it and only showed its
//! status, which now reads "Sync: off".

mod error;
mod group;
mod intake;
pub mod p2p;
pub mod relay;

pub use error::{ErrorCode, SyncError};
pub use group::OtherLedger;
