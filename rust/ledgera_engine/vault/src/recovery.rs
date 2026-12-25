//! The recovery key: 24 characters of the pairing alphabet (120 bits) that the
//! person keeps, shown in groups of four. One per person: it opens both the
//! copy of the group key on the relay and the copy of the ledger key next to
//! the ledger file.

use crate::seal::random_bytes;
use crate::{VaultError, VaultResult};

/// Crockford base32 without I, L, O, U: easy to read aloud and type.
pub const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Characters in a recovery key, without the dashes.
pub const LENGTH: usize = 24;
const GROUP: usize = 4;

/// `N` random characters of the alphabet.
pub fn random_code<const N: usize>() -> String {
    // 256 is a multiple of 32, so `byte % 32` is unbiased.
    random_bytes::<N>()
        .iter()
        .map(|byte| ALPHABET[usize::from(*byte % 32)] as char)
        .collect()
}

/// A new recovery key, as `ABCD-EFGH-…` (six groups of four).
pub fn generate() -> String {
    random_code::<LENGTH>()
        .as_bytes()
        .chunks(GROUP)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// Uppercase, drop separators, and read look-alike letters as digits.
pub fn normalize_code(code: &str) -> String {
    code.trim()
        .to_uppercase()
        .chars()
        .filter(|ch| !matches!(ch, '-' | ' '))
        .map(|ch| match ch {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect()
}

/// The key as typed (any case, spaces or dashes, O for 0, I or L for 1),
/// reduced to its 24 characters.
pub fn normalize(typed: &str) -> VaultResult<String> {
    let plain = normalize_code(typed);
    if plain.len() != LENGTH || !plain.bytes().all(|byte| ALPHABET.contains(&byte)) {
        return Err(VaultError::RecoveryInvalid);
    }
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_has_six_groups_of_the_alphabet() {
        let key = generate();
        assert_eq!(key.len(), LENGTH + 5);
        assert_eq!(key.split('-').count(), 6);
        assert_eq!(normalize(&key).unwrap().len(), LENGTH);
        assert_ne!(generate(), key);
    }

    #[test]
    fn typing_mistakes_are_forgiven_but_the_length_is_not() {
        assert_eq!(
            normalize("abcd efgh-jkmn-pqrs-tvwx-yz01").unwrap(),
            "ABCDEFGHJKMNPQRSTVWXYZ01"
        );
        assert_eq!(
            normalize("ABCD-EFGH-JKMN-PQRS-TVWX-YZOI").unwrap(),
            "ABCDEFGHJKMNPQRSTVWXYZ01"
        );
        for wrong in ["ABCD-EFGH", "ABCD-EFGH-JKMN-PQRS-TVWX-YZ0U"] {
            assert_eq!(normalize(wrong), Err(VaultError::RecoveryInvalid));
        }
    }
}
