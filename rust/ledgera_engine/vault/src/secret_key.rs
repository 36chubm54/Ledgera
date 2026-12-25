use std::fmt;

use zeroize::Zeroizing;

use crate::seal::random_bytes;
use crate::{KEY_BYTES, VaultError, VaultResult};

/// A random key: of one ledger file, or of a person (see `key_file`). Wiped from
/// memory when dropped; its text form is for the system's password store only.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretKey(Zeroizing<[u8; KEY_BYTES]>);

impl SecretKey {
    pub fn random() -> Self {
        Self(Zeroizing::new(random_bytes()))
    }

    pub fn from_bytes(bytes: &[u8]) -> VaultResult<Self> {
        let bytes: [u8; KEY_BYTES] = bytes.try_into().map_err(|_| VaultError::Damaged)?;
        Ok(Self(Zeroizing::new(bytes)))
    }

    /// 64 hexadecimal digits, as [`Self::to_hex`] writes them.
    pub fn from_hex(text: &str) -> VaultResult<Self> {
        let digits = text.trim().as_bytes();
        if digits.len() != 2 * KEY_BYTES {
            return Err(VaultError::Damaged);
        }
        let digit = |byte: u8| (byte as char).to_digit(16).ok_or(VaultError::Damaged);
        let mut bytes = Zeroizing::new([0_u8; KEY_BYTES]);
        for (byte, pair) in bytes.iter_mut().zip(digits.chunks(2)) {
            *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
        }
        Ok(Self(bytes))
    }

    pub fn to_hex(&self) -> Zeroizing<String> {
        Zeroizing::new(self.0.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub fn as_bytes(&self) -> &[u8; KEY_BYTES] {
        &self.0
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretKey(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_form_reads_back_and_nothing_else_does() {
        let key = SecretKey::random();
        assert_eq!(SecretKey::from_hex(&key.to_hex()).unwrap(), key);
        assert_ne!(SecretKey::random(), key);
        assert_eq!(format!("{key:?}"), "SecretKey(..)");
        for wrong in [String::new(), "ab".repeat(31), "zz".repeat(32), "é".repeat(32)] {
            assert_eq!(SecretKey::from_hex(&wrong), Err(VaultError::Damaged));
        }
    }
}
