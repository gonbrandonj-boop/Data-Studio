//! A `data.spk` made in the layout a real one has, for tests here and in the crates that open one
//! (feature `test-support`). Never part of a build that ships.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use super::*;

/// The piece size of the files made here: small, so a short text is kept in pieces.
pub const PIECES_OF: usize = 64;
/// The 16 bytes of the header no one explains: a copy has to keep them.
pub const UNEXPLAINED: [u8; 16] = [0xA5; 16];

pub fn keys(seed: u8) -> SpkKeys {
    fn k<const N: usize>(seed: u8, n: u8) -> [u8; N] {
        std::array::from_fn(|i| seed.wrapping_mul(31).wrapping_add(n).wrapping_add(i as u8))
    }
    SpkKeys::new(k(seed, 1), k(seed, 2), k(seed, 3), k(seed, 4))
}

/// Bytes zstd cannot shrink: a file of them packs above the piece size.
pub fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect()
}

/// A `data.spk` as a real one is laid out: header, files (one in pieces when it packs above [`PIECES_OF`]), piece
/// table, index and trailer.
pub fn real_like(keys: &SpkKeys, files: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut out = vec![0u8; HEADER];
    let (mut records, mut table): (Vec<[u8; RECORD]>, Vec<u8>) = (Vec::new(), Vec::new());
    for (n, (name, plain)) in files.iter().enumerate() {
        let mut data = zstd::bulk::compress(plain, 3).unwrap();
        let mut r = [0u8; RECORD];
        r[0..8].copy_from_slice(&keys.hash(name).to_le_bytes());
        r[8..16].copy_from_slice(&(out.len() as u64).to_le_bytes());
        r[16..24].copy_from_slice(&(data.len() as u64).to_le_bytes());
        r[24..32].copy_from_slice(&(data.len() as u64).to_le_bytes());
        r[32..40].copy_from_slice(&(plain.len() as u64).to_le_bytes());
        if data.len() > PIECES_OF {
            r[40..44].copy_from_slice(&SPLIT.to_le_bytes());
            r[44..48].copy_from_slice(&((table.len() / PIECE) as u32).to_le_bytes());
            r[76..80].copy_from_slice(&(data.len().div_ceil(PIECES_OF) as u32).to_le_bytes());
            for (k, piece) in data.chunks_mut(PIECES_OF).enumerate() {
                let nonce: [u8; 12] = std::array::from_fn(|i| (n * 16 + k * 3 + i) as u8);
                let tag = write::seal(&keys.content, &nonce, piece).unwrap();
                table.extend((out.len() as u64).to_le_bytes());
                table.extend((piece.len() as u32).to_le_bytes());
                table.extend((piece.len() as u32).to_le_bytes());
                table.extend(tag);
                out.extend_from_slice(piece);
            }
        } else {
            let nonce = [n as u8 + 1; 12];
            let tag = write::seal(&keys.content, &nonce, &mut data).unwrap();
            r[40..44].copy_from_slice(&WHOLE.to_le_bytes());
            r[44..48].copy_from_slice(&u32::MAX.to_le_bytes());
            r[48..60].copy_from_slice(&nonce);
            r[60..76].copy_from_slice(&tag);
            out.extend(data);
        }
        records.push(r);
    }
    records.sort_by_key(|r| u64_at(r, 0));
    let plain_index: Vec<u8> = records.iter().flatten().copied().collect();
    let table_at = out.len() as u64;
    out.extend(&table);
    let index_at = out.len() as u64;
    let mut index = zstd::bulk::compress(&plain_index, 19).unwrap();
    let index_nonce = [9u8; 12];
    let index_tag = write::seal(&keys.index, &index_nonce, &mut index).unwrap();
    out.extend(&index);
    let mut head = [0u8; HEADER];
    head[0..4].copy_from_slice(&MAGIC);
    head[4..8].copy_from_slice(&(VERSION << 16).to_le_bytes());
    head[8..16].copy_from_slice(&index_at.to_le_bytes());
    head[16..24].copy_from_slice(&(index.len() as u64).to_le_bytes());
    head[24..32].copy_from_slice(&(plain_index.len() as u64).to_le_bytes());
    head[32..36].copy_from_slice(&(records.len() as u32).to_le_bytes());
    head[36..40].copy_from_slice(&(PIECES_OF as u32).to_le_bytes());
    head[40..52].copy_from_slice(&index_nonce);
    head[52..68].copy_from_slice(&index_tag);
    let mac = mac16(&keys.header[..], &head[..68]);
    head[68..84].copy_from_slice(&mac);
    head[84..100].copy_from_slice(&UNEXPLAINED);
    head[100..108].copy_from_slice(&table_at.to_le_bytes());
    head[108..112].copy_from_slice(&((table.len() / PIECE) as u32).to_le_bytes());
    out[..HEADER].copy_from_slice(&head);
    let mut mac = write::hmac(&keys.header[..]).unwrap();
    mac.update(&out);
    let mut trailer = [0u8; write::TRAILER];
    trailer[..4].copy_from_slice(&write::TRAILER_MAGIC);
    trailer[4..8].copy_from_slice(&(VERSION << 16).to_le_bytes());
    trailer[16..48].copy_from_slice(&mac.finalize().into_bytes());
    out.extend(trailer);
    out
}
