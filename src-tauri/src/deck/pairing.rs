//! One-time pairing offers (QR secret + manual code) and hashed device tokens.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};

const OFFER_TTL_MINUTES: i64 = 5;
const MAX_FAILURES: u32 = 5;
const CODE_LEN: usize = 6;
const CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Clone, PartialEq, Eq)]
pub struct PairingOffer {
    pub secret: String,
    pub code: String,
    pub expires_at: DateTime<Utc>,
}

/// Redacts the secret and the code so they never end up in logs.
impl std::fmt::Debug for PairingOffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingOffer")
            .field("secret", &"<redacted>")
            .field("code", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairError {
    Expired,
    Locked,
    Invalid,
    NoOffer,
}

#[derive(Default)]
pub struct Pairing {
    offer: Option<PairingOffer>,
    failures: u32,
}

impl std::fmt::Debug for Pairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pairing")
            .field("offer", &self.offer) // redacted by PairingOffer's Debug
            .field("failures", &self.failures)
            .finish()
    }
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    // An OS RNG failure is unrecoverable for credential generation; never fall back to weak data.
    getrandom::fill(&mut buf).expect("OS random number generator unavailable");
    buf
}

/// Constant-time equality; differing lengths are simply unequal.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn sha256_hex(input: &str) -> String {
    use std::fmt::Write;
    Sha256::digest(input.as_bytes()).iter().fold(String::with_capacity(64), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

impl Pairing {
    /// Replaces any previous offer and resets the failure counter (this is what unlocks).
    pub fn start(&mut self, now: DateTime<Utc>) -> PairingOffer {
        let secret = URL_SAFE_NO_PAD.encode(random_bytes::<32>());
        // 32 symbols, so masking 5 bits is unbiased.
        let code: String = random_bytes::<CODE_LEN>()
            .iter()
            .map(|b| CODE_ALPHABET[(b & 31) as usize] as char)
            .collect();
        let offer = PairingOffer { secret, code, expires_at: now + Duration::minutes(OFFER_TTL_MINUTES) };
        self.offer = Some(offer.clone());
        self.failures = 0;
        offer
    }

    /// Accepts either the QR secret or the manual code (case-insensitive). The 5th failed
    /// attempt already reports `Locked`. Success consumes the offer.
    pub fn redeem(&mut self, secret_or_code: &str, now: DateTime<Utc>) -> Result<(), PairError> {
        let Some(offer) = self.offer.as_ref() else {
            return Err(PairError::NoOffer);
        };
        if self.failures >= MAX_FAILURES {
            return Err(PairError::Locked);
        }
        if now > offer.expires_at {
            self.offer = None;
            return Err(PairError::Expired);
        }
        let given = secret_or_code.trim();
        // Evaluate both comparisons unconditionally (no short-circuit timing difference).
        let secret_ok = ct_eq(given.as_bytes(), offer.secret.as_bytes());
        let code_ok = ct_eq(given.to_ascii_uppercase().as_bytes(), offer.code.as_bytes());
        if secret_ok | code_ok {
            self.offer = None;
            self.failures = 0;
            Ok(())
        } else {
            self.failures += 1;
            if self.failures >= MAX_FAILURES {
                Err(PairError::Locked)
            } else {
                Err(PairError::Invalid)
            }
        }
    }

    /// Too many wrong attempts on the current offer; only a new offer unlocks.
    pub fn is_locked(&self) -> bool {
        self.offer.is_some() && self.failures >= MAX_FAILURES
    }

    pub fn cancel(&mut self) {
        self.offer = None;
        self.failures = 0;
    }
}

/// Returns `(token, sha256_hex_of_token)`. Only the hash is ever stored.
pub fn new_device_token() -> (String, String) {
    let token = URL_SAFE_NO_PAD.encode(random_bytes::<32>());
    let hash = sha256_hex(&token);
    (token, hash)
}

pub fn token_matches(token: &str, sha256_hex_stored: &str) -> bool {
    ct_eq(sha256_hex(token).as_bytes(), sha256_hex_stored.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-19T12:00:00Z").unwrap().with_timezone(&Utc)
    }

    #[test]
    fn offer_expires_after_5_minutes() {
        let mut p = Pairing::default();
        let o = p.start(t0());
        assert_eq!(o.expires_at, t0() + Duration::minutes(5));
        assert_eq!(p.redeem(&o.secret, t0() + Duration::minutes(5) + Duration::seconds(1)), Err(PairError::Expired));

        let o = p.start(t0());
        assert_eq!(p.redeem(&o.secret, t0() + Duration::minutes(4) + Duration::seconds(59)), Ok(()));
    }

    #[test]
    fn offer_is_single_use() {
        let mut p = Pairing::default();
        assert_eq!(p.redeem("x", t0()), Err(PairError::NoOffer));
        let o = p.start(t0());
        assert_eq!(p.redeem(&o.secret, t0()), Ok(()));
        assert_eq!(p.redeem(&o.secret, t0()), Err(PairError::NoOffer));
        let o = p.start(t0());
        assert_eq!(p.redeem(&o.code, t0()), Ok(()));
        assert_eq!(p.redeem(&o.code, t0()), Err(PairError::NoOffer));
    }

    #[test]
    fn secret_has_32_bytes_and_code_matches_case_insensitively() {
        let mut p = Pairing::default();
        let o = p.start(t0());
        assert_eq!(URL_SAFE_NO_PAD.decode(&o.secret).unwrap().len(), 32);
        assert_eq!(p.redeem(&o.code.to_lowercase(), t0()), Ok(()));
    }

    #[test]
    fn code_is_6_chars_from_alphabet() {
        let mut p = Pairing::default();
        for _ in 0..200 {
            let o = p.start(t0());
            assert_eq!(o.code.len(), 6);
            assert!(o.code.bytes().all(|b| CODE_ALPHABET.contains(&b)), "{}", o.code);
        }
    }

    #[test]
    fn locks_after_5_failures() {
        let mut p = Pairing::default();
        let o = p.start(t0());
        for _ in 0..4 {
            assert_eq!(p.redeem("WRONG1", t0()), Err(PairError::Invalid));
            assert!(!p.is_locked());
        }
        assert_eq!(p.redeem("WRONG1", t0()), Err(PairError::Locked));
        assert!(p.is_locked());
        // even the right secret is refused now
        assert_eq!(p.redeem(&o.secret, t0()), Err(PairError::Locked));
    }

    #[test]
    fn new_offer_unlocks() {
        let mut p = Pairing::default();
        p.start(t0());
        for _ in 0..5 {
            let _ = p.redeem("WRONG1", t0());
        }
        let o = p.start(t0());
        assert_eq!(p.redeem(&o.secret, t0()), Ok(()));
    }

    #[test]
    fn new_offer_invalidates_old_one_and_cancel_clears() {
        let mut p = Pairing::default();
        let old = p.start(t0());
        let new = p.start(t0());
        assert_eq!(p.redeem(&old.secret, t0()), Err(PairError::Invalid));
        p.cancel();
        assert_eq!(p.redeem(&new.secret, t0()), Err(PairError::NoOffer));
    }

    #[test]
    fn debug_redacts_secret_and_code() {
        let mut p = Pairing::default();
        let o = p.start(t0());
        for text in [format!("{o:?}"), format!("{p:?}")] {
            assert!(!text.contains(&o.secret), "{text}");
            assert!(!text.contains(&o.code), "{text}");
            assert!(text.contains("<redacted>"), "{text}");
        }
    }

    #[test]
    fn token_hash_roundtrip() {
        let (token, hash) = new_device_token();
        assert_eq!(URL_SAFE_NO_PAD.decode(&token).unwrap().len(), 32);
        assert_eq!(hash.len(), 64);
        assert!(token_matches(&token, &hash));
        let (other, _) = new_device_token();
        assert_ne!(token, other);
    }

    #[test]
    fn wrong_token_rejected() {
        let (token, hash) = new_device_token();
        assert!(!token_matches("nope", &hash));
        assert!(!token_matches(&token, "00"));
        assert!(!token_matches("", &hash));
    }
}
