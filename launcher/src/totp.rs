//! A code of six digits that changes every thirty seconds, from a secret shared with an
//! authenticator application (RFC 6238, over HOTP as RFC 4226 writes it with HMAC-SHA1: what
//! every such application takes by default). The club's administration asks that code at each of
//! its starts (docs/school-edition/admin.md).
use sha1::{Digest, Sha1};

/// How long a code stays good: seconds.
pub const STEP: u64 = 30;
/// The digits of a code.
pub const DIGITS: u32 = 6;
/// Who the application shows the code under.
pub const ISSUER: &str = "Horizon Club";
/// A secret's length: 160 bits, the most HMAC-SHA1 makes use of.
pub const SECRET: usize = 20;

/// `N` bytes from the operating system's random generator.
pub fn drawn_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("OS random generator");
    bytes
}

/// A new secret, from the operating system's random generator.
pub fn new_secret() -> [u8; SECRET] {
    drawn_bytes::<SECRET>()
}

/// Seconds since the epoch: the time a code is asked of.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The code of `secret` at `now`, seconds since the epoch.
pub fn code(secret: &[u8], now: u64) -> String {
    format!("{:06}", hotp(secret, now / STEP))
}

/// Whether `said` is a code of `secret` around `now`: the step's, the one before's or the one
/// after's, as the clocks of a computer and of a telephone differ. Two codes are compared in
/// the same time whether they agree or not.
pub fn accepts(secret: &[u8], said: &str, now: u64) -> bool {
    let said = said.trim();
    if said.len() != DIGITS as usize || !said.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let step = now / STEP;
    [step.saturating_sub(1), step, step.saturating_add(1)]
        .into_iter()
        .any(|at| same(said.as_bytes(), code(secret, at * STEP).as_bytes()))
}

/// A code of six digits from the operating system's random generator, each as likely as another:
/// a master code.
pub fn drawn() -> String {
    loop {
        let value = u32::from_be_bytes(drawn_bytes::<4>());
        // 4294 whole millions fit in 32 bits; what is above would make the first codes a
        // little more likely.
        if value < 4_294 * 1_000_000 {
            return format!("{:06}", value % 1_000_000);
        }
    }
}

/// The secret as an authenticator application reads it: base32 (RFC 4648), without padding.
pub fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut said = String::new();
    for group in bytes.chunks(5) {
        let (mut held, mut bits) = (0u64, 0u32);
        for byte in group {
            held = (held << 8) | u64::from(*byte);
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                said.push(ALPHABET[(held >> bits & 31) as usize] as char);
            }
        }
        // The last letter carries what is left, then zeros.
        if bits > 0 {
            said.push(ALPHABET[(held << (5 - bits) & 31) as usize] as char);
        }
    }
    said
}

/// A secret as [`base32`] wrote it, whatever its case, the spaces in it and the padding some
/// write. `None` when a letter is not one of the thirty-two, or when the letters make no whole
/// byte.
pub fn unbase32(said: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let letters: Vec<u8> = said
        .trim()
        .trim_end_matches('=')
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .map(|b| b.to_ascii_uppercase())
        .collect();
    let mut bytes = Vec::new();
    for letters in letters.chunks(8) {
        if matches!(letters.len(), 1 | 3 | 6) {
            return None;
        }
        let (mut held, mut bits) = (0u64, 0u32);
        for letter in letters {
            held = (held << 5) | (ALPHABET.iter().position(|l| l == letter)? as u64);
            bits += 5;
        }
        let whole = bits as usize / 8;
        // What the last letter carries beyond the bytes is left out: it is zeros.
        let spare = bits % 8;
        let mut group = [0u8; 5];
        for (at, byte) in group.iter_mut().take(whole).enumerate() {
            *byte = (held >> (spare + 8 * (whole - 1 - at) as u32) & 0xff) as u8;
        }
        bytes.extend_from_slice(&group[..whole]);
    }
    Some(bytes)
}

/// Bytes as lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A text in hexadecimal, as bytes. `None` when a character is not a hexadecimal digit, or when
/// there is an odd number of them.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// What the QR code shows, the key of an authenticator application: `account` is named under
/// the issuer.
pub fn link(secret: &[u8], account: &str) -> String {
    format!(
        "otpauth://totp/{}:{}?secret={}&issuer={}&algorithm=SHA1&digits={DIGITS}&period={STEP}",
        escaped(ISSUER),
        escaped(account),
        base32(secret),
        escaped(ISSUER)
    )
}

/// `text` as an address writes it: its letters, digits, `-`, `.`, `_` and `~` as they are, each
/// other byte as `%` and two hexadecimal digits.
fn escaped(text: &str) -> String {
    let mut said = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            said.push(byte as char);
        } else {
            said.push_str(&format!("%{byte:02X}"));
        }
    }
    said
}

/// HMAC-SHA1 (RFC 2104) of `message` under `key`.
pub fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    const BLOCK: usize = 64;
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        block[..20].copy_from_slice(&Sha1::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |byte: u8| -> Sha1 {
        let mut hasher = Sha1::new();
        hasher.update(block.iter().map(|b| b ^ byte).collect::<Vec<u8>>());
        hasher
    };
    let mut inner = pad(0x36);
    inner.update(message);
    let mut outer = pad(0x5c);
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// The code of a counter (RFC 4226): 31 bits of the digest where its last byte points.
pub fn hotp(secret: &[u8], counter: u64) -> u32 {
    let hash = hmac_sha1(secret, &counter.to_be_bytes());
    let at = usize::from(hash[19] & 0x0f);
    let bits = u32::from_be_bytes([hash[at] & 0x7f, hash[at + 1], hash[at + 2], hash[at + 3]]);
    bits % 10_u32.pow(DIGITS)
}

/// Whether two codes are the same, in the same time whether they are or not.
fn same(one: &[u8], other: &[u8]) -> bool {
    one.len() == other.len()
        && one
            .iter()
            .zip(other)
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(mac: [u8; 20]) -> String {
        mac.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// RFC 2202's test vectors of HMAC-SHA1, with a key longer than the block.
    #[test]
    fn the_mac_is_rfc_2202_s() {
        assert_eq!(
            hex(hmac_sha1(&[0x0b; 20], b"Hi There")),
            "b617318655057264e28bc0b6fb378c8ef146be00"
        );
        assert_eq!(
            hex(hmac_sha1(b"Jefe", b"what do ya want for nothing?")),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
        assert_eq!(
            hex(hmac_sha1(
                &[0xaa; 80],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "aa4ae5e15272d00e95705637ce8a3b55ed402112"
        );
        assert_eq!(
            hex(hmac_sha1(
                &[0xaa; 80],
                b"Test Using Larger Than Block-Size Key and Larger Than One Block-Size Data"
            )),
            "e8e99d0f45237d786d6bbaa7965c7808bbff1a91"
        );
    }

    /// RFC 4226's Appendix D and RFC 6238's Appendix B: a code is what the standards say, for
    /// the secret an authenticator application and the club's administration share.
    #[test]
    fn the_codes_are_rfc_4226_s_and_rfc_6238_s() {
        let secret = b"12345678901234567890";
        let codes = [
            755224, 287082, 359152, 969429, 338314, 254676, 287922, 162583, 399871, 520489,
        ];
        for (count, expected) in codes.into_iter().enumerate() {
            assert_eq!(hotp(secret, count as u64), expected, "count {count}");
        }
        for (at, expected) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(code(secret, at), expected, "at {at}");
        }
        // A code changes with the step, not within it.
        assert_eq!(code(secret, 30), code(secret, 59));
        assert_ne!(code(secret, 59), code(secret, 60));
    }

    /// A code is good for its step and for one step on each side, as clocks differ, and only
    /// then: digits only, six of them, around any spaces.
    #[test]
    fn a_code_is_taken_around_the_clock_s_moment() {
        let secret = b"12345678901234567890";
        // The code of the step 1234567890 is in.
        let at = 1_234_567_890;
        let said = code(secret, at);
        assert!(accepts(secret, &said, at));
        assert!(accepts(secret, &format!("  {said} "), at + STEP));
        assert!(accepts(secret, &said, at - STEP));
        // One step further on each side it is not.
        assert!(!accepts(secret, &said, at + 2 * STEP));
        assert!(!accepts(secret, &said, at - STEP - 1));
        assert!(!accepts(secret, "12345", at));
        assert!(!accepts(secret, "1234567", at));
        assert!(!accepts(secret, "12345a", at));
        assert!(!accepts(secret, "", at));
        assert!(!accepts(b"another secret of 20", &said, at));
    }

    /// The secret as an authenticator application reads it (RFC 4648's test vectors, without
    /// the padding), and the address of the key.
    #[test]
    fn the_secret_is_read_by_an_authenticator_application() {
        for (bytes, said) in [
            (&b"f"[..], "MY"),
            (b"fo", "MZXQ"),
            (b"foo", "MZXW6"),
            (b"foob", "MZXW6YQ"),
            (b"fooba", "MZXW6YTB"),
            (b"foobar", "MZXW6YTBOI"),
        ] {
            assert_eq!(base32(bytes), said);
        }
        assert_eq!(
            base32(b"12345678901234567890"),
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"
        );
        // And it reads back, with the padding and the case some write.
        for text in [
            "MY======",
            "my",
            "MZXQ====",
            "mzxw6",
            "MZXW6YTBOI",
            "GEZDGNBVGY3TQOJQ GEZDGNBVGY3TQOJQ",
        ] {
            assert_eq!(
                base32(&unbase32(text).unwrap()),
                text.trim_end_matches('=').to_uppercase().replace(' ', ""),
                "{text}"
            );
        }
        assert_eq!(unbase32("MZ!"), None);
        assert_eq!(unbase32("MZX"), None);
        assert_eq!(unhex("00ff10").unwrap(), [0x00, 0xff, 0x10]);
        assert_eq!(unhex("0"), None);
        assert_eq!(unhex("0z"), None);
        assert_eq!(super::hex(&[0xde, 0xad, 0xbe]), "deadbe");
        assert_eq!(
            link(b"12345678901234567890", "Bastien Bourez"),
            "otpauth://totp/Horizon%20Club:Bastien%20Bourez?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Horizon%20Club&algorithm=SHA1&digits=6&period=30"
        );
    }

    /// A new secret and a master code come from the random generator: two secrets differ, a
    /// master code is six digits.
    #[test]
    fn a_new_secret_and_a_master_code_are_drawn() {
        assert_ne!(new_secret(), new_secret());
        let mut seen = std::collections::HashSet::new();
        for _ in 0..64 {
            let drawn = drawn();
            assert_eq!(drawn.len(), 6, "{drawn}");
            assert!(drawn.bytes().all(|b| b.is_ascii_digit()), "{drawn}");
            seen.insert(drawn);
        }
        assert!(
            seen.len() > 8,
            "a master code is drawn anew: {}",
            seen.len()
        );
    }
}
