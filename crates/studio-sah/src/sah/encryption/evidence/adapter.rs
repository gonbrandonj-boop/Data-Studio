//! [`Found`] as the detector's [`Hints`], and each source as an [`EvidenceSource`]. Size fields, trailer lengths, a
//! repeating xor, client labels (tried as HKDF info and outside salts) and iteration counts (tried as PBKDF2 rounds)
//! become typed hints (a reference's plain bytes too); what `Hints` has no place for (blobs) becomes notes; callers
//! that want them typed call the sources' `found` directly.

use super::super::detect::hints::{
    BytewiseLayer, ClientLabel, EvidenceSource, Field, Hints, Keystream as HintKeystream,
    KnownPlain, Weighted,
};
use super::super::detect::space::Op;
use super::super::recipe::{Pos, SizeCounts, SizeField};
use super::{ClientScan, Found, Ranked, Reference, Siblings};

/// Mode ids of `space.json` a source may say; other mode names stay in notes.
const MODE_IDS: [&str; 17] = [
    "ecb", "cbc", "cbcCts", "pcbc", "cfb8", "cfb128", "ofb", "ctr", "ige", "gcm", "ccm", "eax",
    "ocb", "siv", "gcmSiv", "stream", "poly1305",
];

fn weighted<T, U>(list: Vec<Ranked<T>>, map: impl Fn(T) -> U) -> Vec<Weighted<U>> {
    list.into_iter()
        .map(|r| Weighted::new(map(r.value), r.weight, r.source))
        .collect()
}

impl From<Found> for Hints {
    fn from(f: Found) -> Self {
        let mut notes = f.notes;
        let source = if f.source.is_empty() {
            "evidence"
        } else {
            f.source
        };
        for m in f.modes.iter().filter(|m| !MODE_IDS.contains(&m.value)) {
            notes.push(format!(
                "{}: looks like {} (weight {:.2})",
                m.source, m.value, m.weight
            ));
        }
        let size_fields = weighted(f.size_fields, |v| SizeField {
            pos: Pos::start(v.offset),
            width: usize::from(v.width),
            big_endian: v.big_endian,
            // It tracks the file's length: the encrypted data's, give or take what lies around it.
            counts: SizeCounts::Cipher,
        });
        let trailer_len = weighted(f.trailer_len, |t| t);
        if !f.blobs.is_empty() {
            notes.push(format!(
                "{source}: {} high-entropy blobs in the client",
                f.blobs.len()
            ));
        }
        let labels = weighted(f.labels, |l| ClientLabel { bytes: l.text });
        let rounds = weighted(f.iterations, |n| n);
        for p in f.primitives.iter().take(8) {
            notes.push(format!(
                "{}: carries {} (weight {:.2})",
                p.source, p.value, p.weight
            ));
        }
        // A pattern that repeats is a bytewise xor over the encrypted bytes, from where it was found.
        let bytewise: Vec<Weighted<BytewiseLayer>> = f
            .keystream
            .as_ref()
            .and_then(|k| {
                let period = k.period?;
                Some(Weighted::new(
                    BytewiseLayer {
                        op: Op::Xor,
                        pre: None,
                        key: zeroize::Zeroizing::new(k.bytes.get(..period)?.to_vec()),
                        start: Pos::start(k.offset),
                        after_cipher: true,
                    },
                    0.8,
                    source,
                ))
            })
            .into_iter()
            .collect();
        let known_keystream = f.keystream.map(|k| HintKeystream {
            offset: k.offset,
            bytes: k.bytes,
            source: source.to_owned(),
        });
        Hints {
            cipher_ids: weighted(f.ciphers, str::to_owned),
            modes: weighted(
                f.modes
                    .into_iter()
                    .filter(|m| MODE_IDS.contains(&m.value))
                    .collect(),
                str::to_owned,
            ),
            nonce_offsets: weighted(f.nonce_offsets, |s| Pos::start(s.offset)),
            salt_offsets: weighted(f.salt_offsets, |s| s.offset),
            header_len: weighted(f.header_len, |h| h),
            chunk_size: weighted(f.chunk_size, |c| c),
            compression: weighted(f.compression, str::to_owned),
            known_keystream,
            fixed_fields: weighted(f.fixed_fields, |s| Field {
                offset: s.offset,
                len: s.len,
            }),
            size_fields,
            trailer_len,
            bytewise,
            notes,
            labels,
            rounds,
            ..Hints::default()
        }
    }
}

/// The most of a reference's plain bytes kept as a known-plain hint.
const KNOWN_PLAIN_MAX: usize = 4096;

impl EvidenceSource for Reference<'_> {
    fn hints(&self, target: &[u8]) -> Hints {
        let mut hints: Hints = self.found(target).into();
        // A whole reference index of the same server: its first bytes (a header the target's likely shares). A known
        // entry: its path, somewhere in the target's plain index.
        let bytes = match self.path {
            // The entry's own name: the index keeps each name apart from its folders.
            Some(path) => path
                .rsplit(|b| matches!(b, b'/' | b'\\'))
                .next()
                .unwrap_or_default()
                .to_vec(),
            None => self.plain[..self.plain.len().min(KNOWN_PLAIN_MAX)].to_vec(),
        };
        if !bytes.is_empty() {
            hints.known_plain.push(Weighted::new(
                KnownPlain { bytes, at: None },
                0.6,
                "reference",
            ));
        }
        hints
    }
}

impl EvidenceSource for ClientScan<'_> {
    fn hints(&self, target: &[u8]) -> Hints {
        self.found(target).into()
    }
}

impl EvidenceSource for Siblings<'_> {
    fn hints(&self, target: &[u8]) -> Hints {
        self.found(target).into()
    }
}
