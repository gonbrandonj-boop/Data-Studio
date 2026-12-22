//! The legacy SData envelope: a 64-byte header
//! (the 40-byte signature, the body's CRC32, its size and 16 bytes nothing reads), then the body SEED-encrypted with
//! [`LEGACY_SCHEDULE`](super::seed::LEGACY_SCHEDULE) in 16-byte blocks.

use super::seed::{LEGACY_SCHEDULE, decrypt_block, encrypt_block};
use crate::error::{FormatError, Result};

pub const SIGNATURE: &[u8; 40] = b"0001CBCEBC5B2784D3FC9A2A9DB84D1C3FEB6E99";
/// The envelope's header: what follows it is the encrypted body.
pub const HEADER: usize = 64;
/// `DecodeLegacySData` refuses a larger file. This is the game's limit, not the studio's: a file over it is one
/// the client would not read, so [`open`] does not read it and [`seal`] does not make it. Episode 8's reader of its
/// own tables ([`open_db`]) has no such bound.
pub const MAX_FILE: usize = 16 * 1024 * 1024;
/// The longest body [`seal`] puts in the envelope: the header and one block short of [`MAX_FILE`].
pub const MAX_BODY: usize = MAX_FILE - HEADER - 16;

pub fn is_enveloped(bytes: &[u8]) -> bool {
    bytes.starts_with(SIGNATURE)
}

/// The CRC32 `DecodeLegacySData` checks (reflected 0xEDB88320, initial and final value all ones).
pub fn crc32(bytes: &[u8]) -> u32 {
    !crc32_on(u32::MAX, bytes)
}

/// Of each byte, its CRC32 step: a byte at a time, not a bit.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = (c >> 1) ^ if c & 1 == 1 { 0xEDB8_8320 } else { 0 };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// The running CRC32 `crc` (not yet inverted) carried over `bytes`.
fn crc32_on(crc: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(crc, |crc, &b| {
        CRC_TABLE[usize::from((crc as u8) ^ b)] ^ (crc >> 8)
    })
}

/// A body at least this long is decrypted on several threads: below it, starting them costs more than it saves.
const PARALLEL_FROM: usize = 1 << 20;

/// Decrypts every whole block of `body` where it lies; a big body's blocks on several threads, each its own blocks
/// (every block is decrypted alone, so the bytes are the same).
fn decrypt_blocks(body: &mut [u8]) {
    let blocks = body.as_chunks_mut::<16>().0;
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    if blocks.len() * 16 < PARALLEL_FROM || threads < 2 {
        for block in blocks {
            decrypt_block(&LEGACY_SCHEDULE, block);
        }
        return;
    }
    let per = blocks.len().div_ceil(threads);
    std::thread::scope(|s| {
        for part in blocks.chunks_mut(per) {
            s.spawn(|| {
                for block in part {
                    decrypt_block(&LEGACY_SCHEDULE, block);
                }
            });
        }
    });
}

/// A file's plain body, as `DecodeLegacySData` reads it: a file without the signature is already plain; an enveloped
/// one is decrypted in `ceil(size / 16)` blocks of its zero-padded body (extra blocks are ignored) and its CRC32
/// checked. Refused: a file over 16 MiB, a header shorter than 64 bytes, a size past the body, a wrong CRC32.
pub fn open(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() > MAX_FILE {
        return Err(FormatError::invalid(
            "SData is larger than 16 MiB: the game's legacy reader refuses such a file",
        ));
    }
    if !is_enveloped(bytes) {
        return Ok(bytes.to_vec());
    }
    let header = bytes
        .get(..HEADER)
        .ok_or_else(|| FormatError::invalid("SData envelope header is truncated"))?;
    let word = |at: usize| {
        u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    let (checksum, size) = (word(40), word(44) as usize);
    let stored = &bytes[HEADER..];
    let blocks = size.div_ceil(16);
    if blocks > stored.len().div_ceil(16) {
        return Err(FormatError::invalid(
            "SData encrypted length does not match header",
        ));
    }
    let mut plain = vec![0u8; blocks * 16];
    let copied = stored.len().min(plain.len());
    plain[..copied].copy_from_slice(&stored[..copied]);
    decrypt_blocks(&mut plain);
    plain.truncate(size);
    if crc32(&plain) != checksum {
        return Err(FormatError::invalid("SData CRC32 verification failed"));
    }
    Ok(plain)
}

/// Encrypts every whole block where it lies.
pub fn encrypt(body: &mut [u8]) {
    for block in body.as_chunks_mut::<16>().0 {
        encrypt_block(&LEGACY_SCHEDULE, block);
    }
}

/// Decrypts what [`encrypt`] encrypted.
pub fn decrypt(body: &mut [u8]) {
    decrypt_blocks(body);
}

/// `plain` in the envelope: the header (signature, CRC32, size, 16 zero bytes), then the body encrypted in whole
/// blocks, the last one zero-padded.
pub fn seal(plain: &[u8]) -> Result<Vec<u8>> {
    let size = u32::try_from(plain.len())
        .ok()
        .filter(|_| plain.len() <= MAX_BODY)
        .ok_or_else(|| {
            FormatError::invalid(
                "SData body is too long for a file of 16 MiB, the most the game's legacy reader takes",
            )
        })?;
    let mut out = Vec::with_capacity(HEADER + plain.len().div_ceil(16) * 16);
    out.extend_from_slice(SIGNATURE);
    out.extend_from_slice(&crc32(plain).to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    for chunk in plain.chunks(16) {
        let mut block = [0u8; 16];
        block[..chunk.len()].copy_from_slice(chunk);
        encrypt_block(&LEGACY_SCHEDULE, &mut block);
        out.extend_from_slice(&block);
    }
    Ok(out)
}

/// Where Episode 8's `DB*` tables keep the padded length of their encrypted body; the CRC32 of the body without its padding is the dword before it.
pub const DB_LENGTH: usize = 48;

/// The plain body of an Episode 8 `DB*` table, whose envelope keeps the body's CRC32 at 44 and its padded length at 48
/// ([`open`] reads a size at 44): the padded body decrypted, cut where the CRC32 matches (padding is under 16 bytes).
/// Refused: a header shorter than 64 bytes, a length past the body or of part of a block, no length the CRC32 matches.
pub fn open_db(bytes: &[u8]) -> Result<Vec<u8>> {
    let header = bytes
        .get(..HEADER)
        .filter(|h| is_enveloped(h))
        .ok_or_else(|| FormatError::invalid("SData envelope header is truncated"))?;
    let word = |at: usize| {
        u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    let (checksum, padded) = (word(DB_LENGTH - 4), word(DB_LENGTH) as usize);
    let mut plain = bytes[HEADER..]
        .get(..padded)
        .filter(|_| padded % 16 == 0)
        .ok_or_else(|| FormatError::invalid("SData encrypted length does not match header"))?
        .to_vec();
    decrypt(&mut plain);
    // The CRC32 of each length the padding allows, the longest first: the body up to the shortest is counted once.
    let shortest = padded.saturating_sub(15);
    let mut crc = crc32_on(u32::MAX, &plain[..shortest]);
    let mut crcs = vec![!crc];
    for &b in &plain[shortest..] {
        crc = crc32_on(crc, &[b]);
        crcs.push(!crc);
    }
    let size = (shortest..=padded)
        .rev()
        .find(|&n| crcs[n - shortest] == checksum)
        // The newer Episode 8 client checks no CRC32 of these files (0x140386A50), and its own fail it: the table's
        // counts must then end it in its padding, as a wrong key or a damaged file would not.
        .or_else(|| table_end(&plain).filter(|&end| end <= padded && end + 16 > padded))
        .ok_or_else(|| FormatError::invalid("SData CRC32 verification failed"))?;
    plain.truncate(size);
    Ok(plain)
}

/// Where an Episode 8 table's body ends by its own counts: a 128-byte header, its columns (a u32 count, each name a
/// byte of length and that many UTF-16 units), a row count and 8 bytes a cell.
fn table_end(plain: &[u8]) -> Option<usize> {
    let word =
        |at: usize| Some(u32::from_le_bytes(plain.get(at..at + 4)?.try_into().ok()?) as usize);
    let columns = word(128)?;
    let mut at = 132usize;
    for _ in 0..columns {
        at = at.checked_add(1 + 2 * usize::from(*plain.get(at)?))?;
    }
    let rows = word(at)?;
    rows.checked_mul(columns)?
        .checked_mul(8)?
        .checked_add(at + 4)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The game's 16 MiB, just below it, at it and above it: a file of exactly 16 MiB is read (plain or sealed), one
    /// byte more is refused; the longest body [`seal`] takes makes a file the reader takes, and one byte more none.
    #[test]
    fn the_games_16_mib_is_kept_at_its_boundary_on_reading_and_on_sealing() {
        let plain = |len: usize| vec![0x5Au8; len];
        for len in [MAX_FILE - 1, MAX_FILE] {
            assert_eq!(open(&plain(len)).unwrap().len(), len, "{len}");
        }
        let over = open(&plain(MAX_FILE + 1)).unwrap_err().to_string();
        assert!(over.contains("16 MiB") && over.contains("game"), "{over}");

        for len in [MAX_BODY - 1, MAX_BODY] {
            let sealed = seal(&plain(len)).unwrap();
            assert!(sealed.len() <= MAX_FILE, "{len}: {}", sealed.len());
            assert!(open(&sealed).unwrap() == plain(len), "{len}");
        }
        let over = seal(&plain(MAX_BODY + 1)).unwrap_err().to_string();
        assert!(over.contains("16 MiB") && over.contains("game"), "{over}");
        // A sealed file grown past 16 MiB by bytes after its body is refused as the client refuses it.
        let mut grown = seal(&plain(MAX_BODY)).unwrap();
        grown.resize(MAX_FILE + 1, 0);
        assert!(open(&grown).is_err());
    }

    /// Episode 8's own envelope has no 16 MiB: a table of 17 MiB opens by it, and the legacy reader refuses the
    /// same file for its size.
    #[test]
    fn an_episode_8_table_over_16_mib_opens_by_its_own_envelope() {
        let body: Vec<u8> = (0..MAX_FILE + (1 << 20) + 5)
            .map(|i| (i * 7 + i / 251) as u8)
            .collect();
        let mut padded = body.clone();
        padded.resize(body.len().next_multiple_of(16), 0);
        let mut file = SIGNATURE.to_vec();
        file.resize(HEADER, 0);
        file[44..48].copy_from_slice(&crc32(&body).to_le_bytes());
        file[48..52].copy_from_slice(&(padded.len() as u32).to_le_bytes());
        encrypt(&mut padded);
        file.extend_from_slice(&padded);
        assert!(open_db(&file).unwrap() == body);
        assert!(open(&file).unwrap_err().to_string().contains("16 MiB"));
    }

    /// The CRC32 a byte at a time is the one a bit at a time; a body big enough for several threads decrypts as one
    /// block after another does.
    #[test]
    fn crc_and_decryption_are_those_of_one_bit_and_one_block_at_a_time() {
        let bitwise = |bytes: &[u8]| {
            !bytes.iter().fold(u32::MAX, |crc, &b| {
                (0..8).fold(crc ^ u32::from(b), |c, _| {
                    (c >> 1) ^ if c & 1 == 1 { 0xEDB8_8320 } else { 0 }
                })
            })
        };
        let body: Vec<u8> = (0..PARALLEL_FROM * 2 + 48)
            .map(|i| (i * 31 + i / 7) as u8)
            .collect();
        for len in [0, 1, 17, 1000, body.len()] {
            assert_eq!(crc32(&body[..len]), bitwise(&body[..len]), "{len}");
        }
        let mut one_by_one = body.clone();
        for block in one_by_one.as_chunks_mut::<16>().0 {
            decrypt_block(&LEGACY_SCHEDULE, block);
        }
        let mut all = body.clone();
        decrypt(&mut all);
        assert!(all == one_by_one);
        encrypt(&mut all);
        assert!(all == body);
    }

    /// An Episode 8 `DB*` table as the game keeps it: the legacy reader refuses it, its own opens it; a
    /// changed byte is refused.
    #[test]
    fn an_episode_8_table_opens_by_its_own_envelope() {
        for len in [1usize, 15, 16, 33, 100] {
            let body: Vec<u8> = (0..len).map(|i| (i * 11 + 5) as u8).collect();
            let mut padded = body.clone();
            padded.resize(len.next_multiple_of(16), 0);
            let mut header = SIGNATURE.to_vec();
            header.resize(HEADER, 0);
            header[44..48].copy_from_slice(&crc32(&body).to_le_bytes());
            header[48..52].copy_from_slice(&(padded.len() as u32).to_le_bytes());
            encrypt(&mut padded);
            let file = [header, padded].concat();
            assert!(open(&file).is_err(), "{len}");
            assert_eq!(open_db(&file).unwrap(), body, "{len}");
            let mut changed = file.clone();
            changed[HEADER] ^= 1;
            assert!(open_db(&changed).unwrap_err().to_string().contains("CRC32"));
        }
        assert!(open_db(&seal(b"a legacy table").unwrap()).is_err());
    }

    /// The newer Episode 8 client's files have a CRC32 that is not of their body, and it checks none: a table whose counts
    /// end it in its padding opens; one whose counts do not, or a changed byte of its counts, does not.
    #[test]
    fn a_table_with_another_crc_opens_by_its_own_counts() {
        let table = |rows: u32| {
            let mut body = vec![0u8; 128];
            body.extend(1u32.to_le_bytes());
            body.push(2);
            body.extend("id".encode_utf16().flat_map(u16::to_le_bytes));
            body.extend(rows.to_le_bytes());
            body.extend((1..=2i64).flat_map(i64::to_le_bytes));
            body
        };
        let file = |body: &[u8]| {
            let mut padded = body.to_vec();
            padded.resize(body.len().next_multiple_of(16), 0);
            let mut header = SIGNATURE.to_vec();
            header.resize(HEADER, 0);
            header[44..48].copy_from_slice(&0xDCF9_EC5Au32.to_le_bytes());
            header[48..52].copy_from_slice(&(padded.len() as u32).to_le_bytes());
            encrypt(&mut padded);
            [header, padded].concat()
        };
        let body = table(2);
        assert_eq!(open_db(&file(&body)).unwrap(), body);
        assert!(
            open_db(&file(&table(3)[..body.len()])).is_err(),
            "its counts go past its end"
        );
        let mut short = table(1);
        short.extend([0u8; 24]);
        assert!(
            open_db(&file(&short)).is_err(),
            "its counts end it a block early"
        );
    }

    #[test]
    fn sealed_bodies_open_again() {
        for len in [0usize, 1, 15, 16, 17, 100, 4096] {
            let plain: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
            let sealed = seal(&plain).unwrap();
            assert!(is_enveloped(&sealed));
            assert_eq!(sealed.len(), HEADER + len.div_ceil(16) * 16, "{len}");
            assert_eq!(&sealed[44..48], &(len as u32).to_le_bytes());
            assert_eq!(open(&sealed).unwrap(), plain, "{len}");
        }
    }

    #[test]
    fn a_plain_body_passes_through() {
        let plain = b"\x02\x00\x00\x00plain body".to_vec();
        assert_eq!(open(&plain).unwrap(), plain);
    }

    #[test]
    fn a_damaged_envelope_is_refused() {
        let sealed = seal(&[1, 2, 3, 4, 5, 6, 7, 8, 9]).unwrap();
        let mut flipped = sealed.clone();
        flipped[HEADER] ^= 1;
        assert!(open(&flipped).unwrap_err().to_string().contains("CRC32"));
        let mut long = sealed.clone();
        long[44..48].copy_from_slice(&17u32.to_le_bytes());
        assert!(open(&long).unwrap_err().to_string().contains("length"));
        assert!(
            open(&sealed[..63])
                .unwrap_err()
                .to_string()
                .contains("truncated")
        );
        let mut huge = SIGNATURE.to_vec();
        huge.resize(MAX_FILE + 1, 0);
        assert!(open(&huge).unwrap_err().to_string().contains("16 MiB"));
        // Bytes after the size's last block are ignored, as the client ignores them.
        let mut extra = sealed;
        extra.extend_from_slice(&[0xEE; 32]);
        assert_eq!(open(&extra).unwrap(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }
}
