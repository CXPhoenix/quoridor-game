//! Commit–reveal for submitted games.
//!
//! When a game ends the browser first sends only a commitment: a SHA-256 hash
//! of the ticket, a random 32-byte salt and the human's moves. The server
//! stores it, one per ticket, and it can never change. Later the browser
//! reveals the salt and moves; the server recomputes the hash and replays the
//! game only if it matches.
//!
//! This is a hiding and binding commitment, not a zero-knowledge proof: the
//! reveal discloses the whole transcript.

use sha2::{Digest, Sha256};

const DOMAIN: &[u8] = b"quoridor-commit-v1";

/// Length of the reveal salt in bytes.
pub const SALT_LEN: usize = 32;

/// `SHA-256(domain || len‖ticket || salt || count || (len‖move)*)`, with every
/// variable-length field prefixed by its u32 big-endian length, so no two
/// different inputs share an encoding.
pub fn commitment<S: AsRef<str>>(ticket: &str, salt: &[u8; SALT_LEN], moves: &[S]) -> [u8; 32] {
    let mut h = Sha256::new();
    let field = |h: &mut Sha256, b: &[u8]| {
        h.update((b.len() as u32).to_be_bytes());
        h.update(b);
    };
    field(&mut h, DOMAIN);
    field(&mut h, ticket.as_bytes());
    h.update(salt);
    h.update((moves.len() as u32).to_be_bytes());
    for m in moves {
        field(&mut h, m.as_ref().as_bytes());
    }
    h.finalize().into()
}

pub fn to_hex(b: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    b.iter().flat_map(|x| [D[(x >> 4) as usize] as char, D[(x & 15) as usize] as char]).collect()
}

/// Parses exactly `N` bytes of lowercase or uppercase hex.
pub fn from_hex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.as_bytes();
    if s.len() != 2 * N {
        return None;
    }
    let nib = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = nib(s[2 * i])? << 4 | nib(s[2 * i + 1])?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SALT: [u8; 32] = [7; 32];

    #[test]
    fn known_vector_is_stable() {
        // Pinned so the browser (WASM) and server can never drift apart silently.
        let c = to_hex(&commitment("t", &SALT, &["e2", "e3h"]));
        // Reference value computed independently with Python's hashlib.
        assert_eq!(c, "e1f7cfdb6de3074a2325cd319c541874f9af528e54ef82351456cd9d1bbbcdc6");
        assert_eq!(c, to_hex(&commitment("t", &SALT, &["e2".to_string(), "e3h".to_string()])));
    }

    #[test]
    fn every_input_changes_the_hash() {
        let base = commitment("t", &SALT, &["e2", "e3"]);
        assert_ne!(base, commitment("u", &SALT, &["e2", "e3"]));
        assert_ne!(base, commitment("t", &[8; 32], &["e2", "e3"]));
        assert_ne!(base, commitment("t", &SALT, &["e3", "e2"]));
        assert_ne!(base, commitment("t", &SALT, &["e2"]));
        // Length prefixes keep moves from sliding across field boundaries.
        assert_ne!(commitment("t", &SALT, &["e2e3"]), commitment("t", &SALT, &["e2", "e3"]));
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(from_hex::<32>(&to_hex(&SALT)), Some(SALT));
        assert_eq!(from_hex::<2>("abCD"), Some([0xab, 0xcd]));
        assert_eq!(from_hex::<2>("abc"), None);
        assert_eq!(from_hex::<2>("zzzz"), None);
    }
}
