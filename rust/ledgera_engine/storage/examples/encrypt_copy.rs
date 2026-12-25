//! Encrypts a COPY of a ledger, to try the locked screen by hand:
//!
//! ```text
//! cargo run -p ledgera_engine_storage --features encryption --example encrypt_copy -- ledger.db copy.db
//! ```
//!
//! Prints the recovery key of the copy. The first ledger is only read.

use ledgera_engine_storage::{copy_ledger, encrypt_ledger};
use ledgera_engine_vault::{KeyFile, SecretKey, recovery};
use std::path::Path;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = args.as_slice() else {
        return Err("usage: encrypt_copy <ledger.db> <copy.db>".to_owned());
    };
    if Path::new(to).exists() {
        return Err(format!("{to} already exists"));
    }
    copy_ledger(from, Path::new(to))?;
    let key = SecretKey::random();
    let recovery_key = recovery::generate();
    let (file, _) =
        KeyFile::first(&key, &recovery_key, false).map_err(|error| format!("{error:?}"))?;
    encrypt_ledger(to, &key, &file)?;
    println!("{recovery_key}");
    Ok(())
}
