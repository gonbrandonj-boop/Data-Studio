//! The owner's tools over an opened client: a fingerprint of its plain bytes kept when the owner confirms it is right
//! (hashes only: never plain bytes, never key bytes), the label a later open earns from it, and a comparison of its
//! entries with a plain reference client.

use std::collections::HashMap;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::doc::Verification;
use crate::file_name::decode_ansi;
use crate::sah::{Protection, Saf, Sah, SahKey};

/// A client's plain index hash, its entries' digests, and whether those are all of them.
pub type ClientDigests = (Option<[u8; 32]>, Vec<EntryDigest>, bool);

/// What a client opened with `keys` holds: the SHA-256 of its plain index (none when it cannot be told), each entry's
/// path, size and plain bytes' SHA-256 (from the data.saf beside `sah`), and whether that is every entry (no data.saf
/// beside it: the index alone). `stored` is the data.sah's bytes as read from `sah`.
pub fn client_digests(sah: &Path, stored: &[u8], keys: &[SahKey]) -> Result<ClientDigests, String> {
    use sha2::{Digest as _, Sha256};
    use zeroize::Zeroizing;
    let index = Sah::parse_with_keys(stored, keys)
        .map_err(|e| format!("The client did not open with this recipe: {e}"))?;
    let plain: Option<Zeroizing<Vec<u8>>> = match &index.protection {
        None => Some(Zeroizing::new(stored.to_vec())),
        Some(Protection::Layered(l)) => l.plain(stored),
        Some(Protection::Encrypted(e)) => e.plain(stored),
        Some(_) => None,
    };
    let index_sha = plain.map(|p| Sha256::digest(p.as_slice()).into());
    let saf_path = sah.with_file_name("data.saf");
    if !saf_path.exists() {
        return Ok((index_sha, Vec::new(), false));
    }
    let mut saf = Saf::open(&saf_path).map_err(|e| format!("Its data.saf did not open: {e}"))?;
    saf.attach_with_index(&index, stored, keys)
        .map_err(|e| format!("Its data.saf did not open with this recipe: {e}"))?;
    let mut entries = Vec::new();
    for (path, f) in index.files() {
        let bytes = Zeroizing::new(saf.read(f.offset, f.size).map_err(|e| {
            format!(
                "{}: did not read, so the client is not confirmed: {e}",
                String::from_utf8_lossy(&path)
            )
        })?);
        entries.push(EntryDigest {
            path,
            size: bytes.len() as u64,
            sha256: Sha256::digest(bytes.as_slice()).into(),
        });
    }
    Ok((index_sha, entries, true))
}

/// What a fingerprint file names itself, and its version.
pub const FINGERPRINT_FORMAT: &str = "sah-owner-fingerprint";
pub const FINGERPRINT_VERSION: u32 = 1;
/// The most entries a fingerprint holds (the index holds fewer).
pub const MAX_FINGERPRINT_ENTRIES: usize = 1 << 22;
/// The longest path an entry's record holds (the game reads 240 bytes).
const MAX_PATH_BYTES: usize = 1024;

/// One entry of an opened client: its path in the index (as stored), its plain size and the SHA-256 of its plain bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryDigest {
    pub path: Vec<u8>,
    pub size: u64,
    pub sha256: [u8; 32],
}

/// One entry as a fingerprint keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FingerprintEntry {
    /// The path as the index stores it, in hex (exact, whatever its code page).
    pub path_hex: String,
    /// The path for people to read (not compared).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// The plain size in bytes.
    pub size: u64,
    /// The SHA-256 of the plain bytes, in hex.
    pub sha256: String,
}

/// What the owner confirmed of a client: hashes of its plain index and of each entry's plain bytes. A later open of
/// the client that matches all of them is verified by it; one that matches what it holds, when it holds less than
/// all, is owner-confirmed; any difference gives neither.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnerFingerprint {
    /// Always `sah-owner-fingerprint`.
    pub format: String,
    /// Always 1.
    pub version: u32,
    /// The SHA-256 of the index written plain, in hex; none when it could not be written plain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_sha256: Option<String>,
    /// Whether `entries` lists every entry of the client (all hashed); when false it lists some, or none.
    #[serde(default)]
    pub complete: bool,
    #[serde(default)]
    pub entries: Vec<FingerprintEntry>,
    /// When it was confirmed, as the owner's tool wrote it (not compared).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub confirmed_at: String,
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn sha_hex(sha: &[u8; 32]) -> String {
    hex::encode(sha)
}

impl OwnerFingerprint {
    /// What the owner confirms of a client: its plain index's hash and its entries' (all of them when `complete`).
    pub fn of(index_sha256: Option<[u8; 32]>, entries: &[EntryDigest], complete: bool) -> Self {
        Self {
            format: FINGERPRINT_FORMAT.into(),
            version: FINGERPRINT_VERSION,
            index_sha256: index_sha256.as_ref().map(sha_hex),
            complete,
            entries: entries
                .iter()
                .map(|e| FingerprintEntry {
                    path_hex: hex::encode(&e.path),
                    path: decode_ansi(&e.path),
                    size: e.size,
                    sha256: sha_hex(&e.sha256),
                })
                .collect(),
            confirmed_at: String::new(),
        }
    }

    /// A fingerprint file read and checked: its format and version, hex fields of the right length, no path twice.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let fp: Self = serde_json::from_slice(bytes).map_err(|e| {
            let mut why = e.to_string();
            super::doc::cut(&mut why, 200);
            format!("not an owner fingerprint file: {why}")
        })?;
        fp.check()?;
        Ok(fp)
    }

    pub fn to_json(&self) -> Result<String, String> {
        self.check()?;
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn check(&self) -> Result<(), String> {
        if self.format != FINGERPRINT_FORMAT || self.version != FINGERPRINT_VERSION {
            return Err(format!(
                "an owner fingerprint says format \"{FINGERPRINT_FORMAT}\", version {FINGERPRINT_VERSION}"
            ));
        }
        if self
            .index_sha256
            .as_deref()
            .is_some_and(|s| !is_sha256_hex(s))
        {
            return Err("an owner fingerprint's indexSha256 is 64 hex digits".into());
        }
        // Nothing to compare would label any client confirmed.
        if self.index_sha256.is_none() && self.entries.is_empty() {
            return Err("an owner fingerprint holds the index's hash or an entry's".into());
        }
        if self.entries.len() > MAX_FINGERPRINT_ENTRIES {
            return Err(format!(
                "an owner fingerprint holds at most {MAX_FINGERPRINT_ENTRIES} entries"
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for e in &self.entries {
            let path = hex::decode(&e.path_hex).map_err(|_| "an entry's pathHex is hex")?;
            if path.is_empty() || path.len() > MAX_PATH_BYTES {
                return Err(format!("an entry's path is 1 to {MAX_PATH_BYTES} bytes"));
            }
            if !is_sha256_hex(&e.sha256) {
                return Err("an entry's sha256 is 64 hex digits".into());
            }
            if !seen.insert(e.path_hex.to_ascii_lowercase()) {
                return Err("an owner fingerprint lists a path twice".into());
            }
        }
        Ok(())
    }

    /// The label an open earns from this fingerprint: verified when it holds the index's hash and every entry's
    /// (`complete`) and the open matches all of them, entry for entry; owner-confirmed when it holds less and the open
    /// matches all it holds; none (the open keeps its own label) on any difference: a hash, a size, an entry missing
    /// from either side.
    pub fn label(
        &self,
        index_sha256: Option<[u8; 32]>,
        entries: &[EntryDigest],
    ) -> Option<Verification> {
        if self.check().is_err() {
            return None;
        }
        let index_kept = self.index_sha256.as_deref();
        let index_now = index_sha256.as_ref().map(sha_hex);
        if let Some(kept) = index_kept
            && index_now
                .as_deref()
                .is_none_or(|now| !now.eq_ignore_ascii_case(kept))
        {
            return None;
        }
        let now: HashMap<String, &EntryDigest> =
            entries.iter().map(|e| (hex::encode(&e.path), e)).collect();
        if now.len() != entries.len() {
            // The same path twice in the client: which one was confirmed cannot be told.
            return None;
        }
        for kept in &self.entries {
            let matches = now
                .get(&kept.path_hex.to_ascii_lowercase())
                .is_some_and(|e| {
                    e.size == kept.size && sha_hex(&e.sha256).eq_ignore_ascii_case(&kept.sha256)
                });
            if !matches {
                return None;
            }
        }
        let whole = self.complete && index_kept.is_some() && self.entries.len() == entries.len();
        if self.complete && self.entries.len() != entries.len() {
            // A complete fingerprint and an entry it does not know: the client is not the one confirmed.
            return None;
        }
        Some(if whole {
            Verification::VerifiedFingerprint
        } else {
            Verification::OwnerConfirmed
        })
    }
}

/// An entry of the client that differs from the reference's of the same path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Differing {
    pub path: String,
    pub path_hex: String,
    pub size: u64,
    pub reference_size: u64,
    /// The first byte offset at which they differ (the shorter one's length when one is a prefix of the other);
    /// none when it was not looked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_offset: Option<u64>,
}

/// A client's entries against a plain reference's, matched by path.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub matching: usize,
    pub differing: Vec<Differing>,
    /// In the reference, not in the client.
    pub missing: Vec<String>,
    /// In the client, not in the reference.
    pub extra: Vec<String>,
}

impl Comparison {
    pub fn same(&self) -> bool {
        self.differing.is_empty() && self.missing.is_empty() && self.extra.is_empty()
    }
}

/// `ours` against `theirs` (the reference), matched by path. `first_offset` is asked for each differing path (its
/// stored bytes) and may read both entries to say where they first differ.
pub fn compare(
    ours: &[EntryDigest],
    theirs: &[EntryDigest],
    first_offset: &mut dyn FnMut(&[u8]) -> Option<u64>,
) -> Comparison {
    let reference: HashMap<&[u8], &EntryDigest> =
        theirs.iter().map(|e| (e.path.as_slice(), e)).collect();
    let mut out = Comparison::default();
    let mut seen = std::collections::HashSet::new();
    for e in ours {
        seen.insert(e.path.as_slice());
        match reference.get(e.path.as_slice()) {
            None => out.extra.push(decode_ansi(&e.path)),
            Some(r) if r.size == e.size && r.sha256 == e.sha256 => out.matching += 1,
            Some(r) => out.differing.push(Differing {
                path: decode_ansi(&e.path),
                path_hex: hex::encode(&e.path),
                size: e.size,
                reference_size: r.size,
                first_offset: first_offset(&e.path),
            }),
        }
    }
    out.missing = theirs
        .iter()
        .filter(|e| !seen.contains(e.path.as_slice()))
        .map(|e| decode_ansi(&e.path))
        .collect();
    out
}

/// Where `a` and `b` first differ: the first unequal byte, or the shorter one's length; none when equal.
pub fn first_difference(a: &[u8], b: &[u8]) -> Option<u64> {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .or_else(|| (a.len() != b.len()).then(|| a.len().min(b.len())))
        .map(|n| n as u64)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn e(path: &str, body: &[u8]) -> EntryDigest {
        use sha2::Digest as _;
        EntryDigest {
            path: path.as_bytes().to_vec(),
            size: body.len() as u64,
            sha256: sha2::Sha256::digest(body).into(),
        }
    }

    fn client() -> (Option<[u8; 32]>, Vec<EntryDigest>) {
        (
            Some([7; 32]),
            vec![e("a\\x.dds", b"one"), e("b.txt", b"two")],
        )
    }

    /// Only a full match verifies; a fingerprint holding less is owner-confirmed when all it holds matches; any
    /// difference (index, bytes, size, an entry more or less) gives neither label.
    #[test]
    fn labels_come_only_from_a_match() {
        let (index, entries) = client();
        let full = OwnerFingerprint::of(index, &entries, true);
        assert_eq!(
            full.label(index, &entries),
            Some(Verification::VerifiedFingerprint)
        );
        // Order does not matter.
        let rev: Vec<_> = entries.iter().rev().cloned().collect();
        assert_eq!(
            full.label(index, &rev),
            Some(Verification::VerifiedFingerprint)
        );
        // Partial fingerprints: some entries, no entries, no index hash.
        let some = OwnerFingerprint::of(index, &entries[..1], false);
        assert_eq!(
            some.label(index, &entries),
            Some(Verification::OwnerConfirmed)
        );
        // One that holds nothing labels nothing.
        let bare = OwnerFingerprint::of(None, &[], false);
        assert_eq!(bare.label(index, &entries), None);
        assert!(bare.check().is_err());
        let no_index = OwnerFingerprint::of(None, &entries, true);
        assert_eq!(
            no_index.label(index, &entries),
            Some(Verification::OwnerConfirmed)
        );
        // Mismatches.
        assert_eq!(full.label(Some([8; 32]), &entries), None);
        assert_eq!(full.label(None, &entries), None);
        let mut other = entries.clone();
        other[1] = e("b.txt", b"tw0");
        assert_eq!(full.label(index, &other), None);
        assert_eq!(
            some.label(index, &[other[1].clone(), entries[0].clone()]),
            Some(Verification::OwnerConfirmed)
        );
        other[0].size += 1;
        assert_eq!(some.label(index, &other), None);
        assert_eq!(full.label(index, &entries[..1]), None);
        let more = [entries.clone(), vec![e("c", b"")]].concat();
        assert_eq!(full.label(index, &more), None);
        // A partial fingerprint whose entry is gone from the client.
        assert_eq!(some.label(index, &entries[1..]), None);
        // The same path twice in the client.
        let twice = [entries.clone(), vec![entries[0].clone()]].concat();
        assert_eq!(some.label(index, &twice), None);
    }

    #[test]
    fn fingerprint_files_hold_hashes_only_and_are_checked() {
        let (index, entries) = client();
        let fp = OwnerFingerprint::of(index, &entries, true);
        let text = fp.to_json().unwrap();
        assert!(!text.contains("one") && !text.contains("two"));
        assert_eq!(OwnerFingerprint::from_json(text.as_bytes()).unwrap(), fp);
        for bad in [
            text.replace("sah-owner-fingerprint", "other"),
            text.replace("\"version\": 1", "\"version\": 2"),
            text.replace("\"complete\": true", "\"complete\": true, \"plain\": \"x\""),
            text.replacen(&hex::encode([7u8; 32]), "07", 1),
            text.replacen(&hex::encode(b"b.txt"), &hex::encode(b"a\\x.dds"), 1),
        ] {
            assert!(
                OwnerFingerprint::from_json(bad.as_bytes()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_comparison_says_what_matches_differs_and_is_missing() {
        let ours = vec![e("a", b"same"), e("b", b"abcd"), e("c", b"extra")];
        let theirs = vec![e("a", b"same"), e("b", b"abXd"), e("d", b"gone")];
        let c = compare(&ours, &theirs, &mut |p| {
            assert_eq!(p, b"b");
            first_difference(b"abcd", b"abXd")
        });
        assert_eq!(c.matching, 1);
        assert_eq!(c.differing.len(), 1);
        assert_eq!(c.differing[0].first_offset, Some(2));
        assert_eq!(c.missing, ["d"]);
        assert_eq!(c.extra, ["c"]);
        assert!(!c.same());
        assert_eq!(first_difference(b"ab", b"abc"), Some(2));
        assert_eq!(first_difference(b"ab", b"ab"), None);
    }
}
