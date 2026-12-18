//! Hint accuracy on the blind evidence corpus (synthetic clients and archives; the holdouts are never read), and the
//! speed runs. `#[ignore]`d: run with `cargo test --release -p studio-sah evidence::corpus_tests -- --ignored
//! --nocapture`. The corpus folder is `SAH_EVIDENCE_DIR`; with none set they pass without reading anything.

use std::path::PathBuf;
use std::time::Instant;

use serde_json::Value;

use super::client::ClientScan;
use super::*;

fn corpus() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("SAH_EVIDENCE_DIR")?);
    assert!(!dir.to_string_lossy().contains("holdout"));
    dir.is_dir().then_some(dir)
}

/// The answer files of one evidence set.
fn answers(set: &str) -> Vec<(PathBuf, Value)> {
    let Some(dir) = corpus() else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, Value)> = std::fs::read_dir(dir.join(set).join("answers"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect::<Vec<PathBuf>>()
        })
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p: PathBuf| {
            let v: Value = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?;
            let case = dir.join(set).join("cases").join(v["id"].as_str()?);
            Some((case, v))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Hits out of tries, per field; and cases where the evidence cannot show a field, which are not misses.
#[derive(Default)]
struct Score {
    hits: Vec<(String, u32, u32)>,
    undeterminable: Vec<(String, u32)>,
}

impl Score {
    fn count(&mut self, field: &str, hit: bool) {
        match self.hits.iter_mut().find(|f| f.0 == field) {
            Some(f) => {
                f.1 += u32::from(hit);
                f.2 += 1;
            }
            None => self.hits.push((field.to_string(), u32::from(hit), 1)),
        }
    }

    /// A case where `field` is not determinable from this evidence, and why.
    fn skip(&mut self, field: &str, why: &str) {
        let key = format!("{field}: {why}");
        match self.undeterminable.iter_mut().find(|f| f.0 == key) {
            Some(f) => f.1 += 1,
            None => self.undeterminable.push((key, 1)),
        }
    }

    fn print(&self, title: &str) {
        println!("== {title} (accuracy over determinable cases)");
        for (field, hit, n) in &self.hits {
            println!(
                "  {field:<56} {hit:>4}/{n:<4} {:>5.1}%",
                100.0 * f64::from(*hit) / f64::from((*n).max(1))
            );
        }
        if !self.undeterminable.is_empty() {
            println!("  -- not determinable from this evidence (not counted above)");
            for (why, n) in &self.undeterminable {
                println!("  {why:<56} {n:>4}");
            }
        }
    }
}

fn top<T: PartialEq>(list: &[Ranked<T>], k: usize, want: &T) -> bool {
    list.iter().take(k).any(|r| &r.value == want)
}

fn size_truth(v: &Value) -> Option<(usize, u8, bool)> {
    let at = v["container"]["size_field"].as_array()?;
    let kind = v["point"]["size_field"]["kind"].as_str()?;
    Some((
        at[0].as_u64()? as usize,
        at[1].as_u64()? as u8,
        kind.ends_with("be"),
    ))
}

fn size_hit(found: &Found, want: (usize, u8, bool), k: usize) -> bool {
    found
        .size_fields
        .iter()
        .take(k)
        .any(|r| (r.value.offset, r.value.width, r.value.big_endian) == want)
}

/// The corpus names ciphers as the DCS table does; hints use `space.json` ids.
fn cipher_id(name: &str) -> String {
    if name == "3DES" {
        "tripleDes".into()
    } else {
        name.to_ascii_lowercase()
    }
}

fn family(name: &str) -> &str {
    if matches!(name, "zlib" | "deflate" | "gzip") {
        "deflate-family"
    } else {
        name
    }
}

#[test]
#[ignore = "reads the evidence corpus; prints accuracy"]
fn reference_accuracy() {
    let mut s = Score::default();
    let mut slowest = 0f64;
    for set in ["reference-seed-41", "reference-siv-seed-141"] {
        for (case, v) in answers(set) {
            let (Ok(target), Ok(reference)) = (
                std::fs::read(case.join("data.sah")),
                std::fs::read(case.join("reference.sah")),
            ) else {
                continue;
            };
            let start = Instant::now();
            let found = Reference {
                plain: &reference,
                path: None,
            }
            .found(&target);
            slowest = slowest.max(start.elapsed().as_secs_f64());
            let p = &v["point"];
            let transform = match p["transform"].as_str().unwrap_or("none") {
                "lz4" => "lz4Frame",
                t => t,
            };
            s.count("compression top-1", top(&found.compression, 1, &transform));
            s.count("compression top-2", top(&found.compression, 2, &transform));
            let fam = found
                .compression
                .first()
                .map(|r| family(r.value))
                .unwrap_or("");
            s.count("compression family top-1", fam == family(transform));
            s.count(
                "compressed-or-not top-1",
                (fam == "none") == (transform == "none"),
            );
            let ecb = p["mode"].as_str() == Some("ECB");
            let said_ecb = top(&found.modes, 1, &"ecb");
            if ecb {
                s.count(&format!("ECB found (transform {transform})"), said_ecb);
            } else {
                s.count("ECB not claimed on non-ECB", !said_ecb);
            }
            if let Some(want) = size_truth(&v) {
                s.count("size field top-1 (single file)", size_hit(&found, want, 1));
                s.count("size field top-3 (single file)", size_hit(&found, want, 3));
            }
            s.count(
                "no keystream claimed (no pure-xor case here)",
                found.keystream.is_none(),
            );
        }
    }
    s.print("reference");
    println!("  slowest hints: {slowest:.3} s");
}

/// Modes whose keystream does not depend on the cipher text: a pattern xored over the cipher text survives a right-key
/// decryption as plain xor pattern. Any other mode garbles the plain text instead.
const KEYSTREAM_MODES: [&str; 7] = [
    "STREAM",
    "CTR",
    "OFB",
    "GCM",
    "CCM",
    "EAX",
    "ChaCha20-Poly1305",
];

/// Why a right-key decryption of this xor case does not show the pattern, if it does not.
fn xor_undeterminable(v: &Value) -> Option<&'static str> {
    let p = &v["point"];
    if v["twist"]["xor_where"].as_str() == Some("before") {
        return None;
    }
    if !KEYSTREAM_MODES.contains(&p["mode"].as_str().unwrap_or("")) {
        return Some("xor_after under a chained mode (decryption garbles)");
    }
    if p["chunks"]["size"].as_u64().unwrap_or(0) > 0 {
        return Some("xor_after over per-chunk nonces and tags (decryption garbles)");
    }
    if p["transform"].as_str().unwrap_or("none") != "none" {
        return Some("xor_after over a compressed body (no plain statistics)");
    }
    None
}

#[test]
#[ignore = "reads the evidence corpus; prints accuracy"]
fn xor_recovery() {
    let mut s = Score::default();
    let mut causes = Score::default();
    for set in ["reference-seed-41", "reference-siv-seed-141"] {
        for (case, v) in answers(set) {
            let twist = &v["twist"];
            let (Some(kind), Some(hex_pattern)) =
                (twist["kind"].as_str(), twist["xor_hex"].as_str())
            else {
                continue;
            };
            let form = v["evidence"]["form"].as_str().unwrap_or("");
            let field = format!("xor pattern ({kind}, {form})");
            if let Some(why) = xor_undeterminable(&v) {
                s.skip(&field, why);
                continue;
            }
            let id = v["id"].as_str().unwrap_or("");
            let (Ok(plain), Ok(pattern)) = (
                std::fs::read(case.join("../../answers").join(id).join("data.sah")),
                hex::decode(hex_pattern),
            ) else {
                continue;
            };
            let (reference, path) = match form {
                "known_entry" => (
                    std::fs::read(case.join("known-entry.bin")).unwrap_or_default(),
                    std::fs::read(case.join("known-entry.path")).ok(),
                ),
                _ => (
                    std::fs::read(case.join("reference.sah")).unwrap_or_default(),
                    None,
                ),
            };
            // What a right-key decryption gives: the plain archive with the pattern from its first byte.
            let cand: Vec<u8> = plain
                .iter()
                .enumerate()
                .map(|(i, b)| b ^ pattern[i % pattern.len()])
                .collect();
            let a = Reference {
                plain: &reference,
                path: path.as_deref(),
            }
            .align(&cand);
            let got = a.xor.as_ref().map(|x| {
                let mut b = x.bytes.to_vec();
                let phase = x.offset % b.len().max(1);
                b.rotate_right(phase);
                b
            });
            let ok = got.as_deref() == Some(&pattern[..]);
            s.count(&field, ok);
            if path.is_some() {
                s.count("known entry: a path name located", a.path_at.is_some());
            }
            let cause = match &got {
                _ if ok => "recovered",
                None => "nothing found",
                Some(b)
                    if b.len() != pattern.len()
                        && (b.len() % pattern.len() == 0 || pattern.len() % b.len() == 0) =>
                {
                    "period a multiple or divisor of the true one"
                }
                Some(b) if b.len() != pattern.len() => "other period",
                Some(_) => "right period, some key bytes wrong",
            };
            causes.skip("outcome", cause);
            if std::env::var_os("EVIDENCE_VERBOSE").is_some() && !ok {
                let same = plain
                    .iter()
                    .zip(&reference)
                    .take(65536)
                    .filter(|(a, b)| a == b)
                    .count();
                println!(
                    "  miss {id} {kind} {form} len {} plain {} ref {} same-offset equal {same} got {:?}",
                    pattern.len(),
                    plain.len(),
                    reference.len(),
                    a.bytewise
                );
            }
        }
    }
    s.print("xor pattern recovery from a right-key decryption");
    causes.print("outcomes");
}

/// The codec `align` names on a right decryption of a compressed case: the plain archive re-encoded with the case's
/// codec (its default level; the stream header is what counts), block padding after it.
#[test]
#[ignore = "reads the evidence corpus; prints accuracy"]
fn codec_from_a_right_decryption() {
    use studio_crypt::codec::{Codec, encode};
    let mut s = Score::default();
    for set in ["reference-seed-41", "reference-siv-seed-141"] {
        for (case, v) in answers(set) {
            let codec = match v["point"]["transform"].as_str().unwrap_or("none") {
                "zlib" => Codec::Zlib { level: None },
                "deflate" => Codec::Deflate { level: None },
                "gzip" => Codec::Gzip { level: None },
                "zstd" => Codec::Zstd { level: None },
                "lz4" => Codec::Lz4Frame,
                _ => continue,
            };
            let id = v["id"].as_str().unwrap_or("");
            let Ok(plain) = std::fs::read(case.join("../../answers").join(id).join("data.sah"))
            else {
                continue;
            };
            let form = v["evidence"]["form"].as_str().unwrap_or("");
            let (reference, path) = match form {
                "known_entry" => (
                    std::fs::read(case.join("known-entry.bin")).unwrap_or_default(),
                    std::fs::read(case.join("known-entry.path")).ok(),
                ),
                _ => (
                    std::fs::read(case.join("reference.sah")).unwrap_or_default(),
                    None,
                ),
            };
            let Ok(mut cand) = encode(&codec, &plain) else {
                continue;
            };
            cand.extend([9u8; 13]);
            let got = Reference {
                plain: &reference,
                path: path.as_deref(),
            }
            .align(&cand)
            .codec;
            let want = if codec == Codec::Lz4Frame {
                "lz4Frame"
            } else {
                codec.name()
            };
            s.count(&format!("codec named exactly ({form})"), got == Some(want));
            if got != Some(want) && std::env::var_os("EVIDENCE_VERBOSE").is_some() {
                println!(
                    "  miss {id} {form} want {want} got {got:?} head {:02x?}",
                    &cand[..8]
                );
            }
            // And never on the cipher text itself.
            if let Ok(target) = std::fs::read(case.join("data.sah")) {
                let on_cipher = align(&target, &reference).codec;
                s.count("no codec named on the cipher text", on_cipher.is_none());
                if on_cipher.is_some() && std::env::var_os("EVIDENCE_VERBOSE").is_some() {
                    println!("  false {id} {on_cipher:?} mode {}", v["point"]["mode"]);
                }
            }
        }
    }
    s.print("codec from a right decryption");
}

#[test]
#[ignore = "reads the evidence corpus; prints accuracy"]
fn client_accuracy() {
    let mut s = Score::default();
    let mut slowest = 0f64;
    for (case, v) in answers("client-seed-42") {
        let (Ok(client), Ok(target)) = (
            std::fs::read(case.join("client.exe")),
            std::fs::read(case.join("data.sah")),
        ) else {
            continue;
        };
        let start = Instant::now();
        let found = ClientScan { client: &client }.found(&target);
        slowest = slowest.max(start.elapsed().as_secs_f64());
        let cipher = cipher_id(v["point"]["cipher"].as_str().unwrap_or(""));
        let cipher = cipher.as_str();
        // The leading group: every cipher tied at the top weight.
        let best = found.ciphers.first().map_or(0.0, |r| r.weight);
        let group: Vec<&str> = found
            .ciphers
            .iter()
            .filter(|r| r.weight >= best)
            .map(|r| r.value)
            .collect();
        s.count("cipher in the top (tied) group", group.contains(&cipher));
        if group.len() > 1 && group.contains(&cipher) {
            s.skip("cipher top-1 member", "tied group the client cannot split");
        } else {
            s.count("cipher top-1 member", top(&found.ciphers, 1, &cipher));
        }
        s.count("cipher top-3", top(&found.ciphers, 3, &cipher));
        let planted = v["evidence"]["planted_file_offsets"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        for (what, at) in &planted {
            let offset = at[0].as_u64().unwrap_or(0) as usize;
            if std::env::var_os("EVIDENCE_VERBOSE").is_some() {
                let hit = found
                    .notes
                    .iter()
                    .any(|n| n.contains(&format!("{offset:#x}")));
                let blobs: Vec<_> = found
                    .blobs
                    .iter()
                    .take(4)
                    .map(|b| (b.value.offset, b.value.len))
                    .collect();
                let its: Vec<_> = found
                    .iterations
                    .iter()
                    .take(4)
                    .map(|r| (r.value, r.weight))
                    .collect();
                println!(
                    "    {what} at {offset}: table hit {hit}, blobs {blobs:?}, iterations {its:?}"
                );
            }
            if what.starts_with("constants") {
                s.count(
                    "planted table found",
                    found
                        .notes
                        .iter()
                        .any(|n| n.contains(&format!("{offset:#x}"))),
                );
            } else if what.contains("label") {
                s.count(
                    "label top-1",
                    found
                        .labels
                        .first()
                        .is_some_and(|l| l.value.offset == offset),
                );
                s.count(
                    "label top-3",
                    found
                        .labels
                        .iter()
                        .take(3)
                        .any(|l| l.value.offset == offset),
                );
            } else if what.contains("blob") {
                s.count(
                    "blob top-1",
                    found
                        .blobs
                        .first()
                        .is_some_and(|b| b.value.offset == offset),
                );
                s.count(
                    "blob top-3",
                    found.blobs.iter().take(3).any(|b| b.value.offset == offset),
                );
            } else if what.starts_with("iterations") {
                let value = u32::from_le_bytes(client[offset..offset + 4].try_into().unwrap());
                s.count("iterations top-1", top(&found.iterations, 1, &value));
                s.count("iterations top-3", top(&found.iterations, 3, &value));
            }
        }
    }
    s.print("client");
    println!("  slowest scan: {slowest:.3} s");
}

/// Whether the files' lengths can show the chunk size: a size field giving each file's plain length, and files whose
/// chunk counts differ (overhead grows by a chunk's worth between them).
fn chunk_visibility(v: &Value, files: &[&[u8]]) -> Result<(), &'static str> {
    let p = &v["point"];
    if p["size_field"]["counts"].as_str() != Some("plain") {
        return Err("no size field holding the plain length");
    }
    let (at, width, be) = size_truth(v).ok_or("no size field holding the plain length")?;
    let size = p["chunks"]["size"].as_u64().unwrap_or(0);
    let tag = p["tag_len"].as_u64().unwrap_or(0);
    let plain = if p["chunks"]["counts"].as_str() == Some("plain+tag") {
        size - tag
    } else {
        size
    };
    let mut counts: Vec<u64> = files
        .iter()
        .filter_map(|f| read_uint(f, at, usize::from(width), be))
        .map(|value| value.div_ceil(plain.max(1)))
        .collect();
    counts.sort_unstable();
    counts.dedup();
    if counts.len() < 2 {
        Err("every file has the same chunk count")
    } else {
        Ok(())
    }
}

#[test]
#[ignore = "reads the evidence corpus; prints accuracy"]
fn siblings_accuracy() {
    let mut s = Score::default();
    let mut slowest = 0f64;
    for set in ["siblings-seed-43", "siblings-siv-seed-143"] {
        for (case, v) in answers(set) {
            let Ok(target) = std::fs::read(case.join("data.sah")) else {
                continue;
            };
            let others: Vec<Vec<u8>> = (1..64)
                .map_while(|i| std::fs::read(case.join(format!("sibling-{i}.sah"))).ok())
                .collect();
            let refs: Vec<&[u8]> = others.iter().map(Vec::as_slice).collect();
            let start = Instant::now();
            let found = Siblings {
                others: &refs,
                plains: &[],
            }
            .found(&target);
            slowest = slowest.max(start.elapsed().as_secs_f64());
            let (p, c) = (&v["point"], &v["container"]);
            let kind = p["header_kind"].as_str().unwrap_or("?");
            let header = c["len"].as_u64().unwrap_or(0) as usize;
            s.count(
                &format!("header length top-1 ({kind} header)"),
                top(&found.header_len, 1, &header),
            );
            s.count(
                &format!("header length top-3 ({kind} header)"),
                top(&found.header_len, 3, &header),
            );
            if let Some(want) = size_truth(&v) {
                s.count("size field top-1", size_hit(&found, want, 1));
                s.count("size field top-2", size_hit(&found, want, 2));
            }
            if let Some(salt) = c["salted_salt"].as_array() {
                let want = Span {
                    offset: salt[0].as_u64().unwrap_or(0) as usize,
                    len: salt[1].as_u64().unwrap_or(0) as usize,
                };
                s.count("salt span top-1", top(&found.salt_offsets, 1, &want));
            }
            if let Some(n) = c["nonce_at"].as_array() {
                let want = Span {
                    offset: n[0].as_u64().unwrap_or(0) as usize,
                    len: n[1].as_u64().unwrap_or(0) as usize,
                };
                let source = p["nonce_source"].as_str().unwrap_or("?");
                s.count(
                    &format!("nonce span top-3 (nonce {source})"),
                    top(&found.nonce_offsets, 3, &want),
                );
                s.count(
                    &format!("nonce offset top-3 (nonce {source})"),
                    found
                        .nonce_offsets
                        .iter()
                        .take(3)
                        .any(|r| r.value.offset == want.offset),
                );
            }
            let chunk = p["chunks"]["size"].as_u64().unwrap_or(0) as usize;
            if chunk > 0 {
                let mut files = vec![target.as_slice()];
                files.extend(&refs);
                match chunk_visibility(&v, &files) {
                    Err(why) => s.skip("chunk size", why),
                    Ok(()) => {
                        s.count(
                            "chunk size top-1 (determinable)",
                            top(&found.chunk_size, 1, &chunk),
                        );
                        s.count(
                            "chunk size top-3 (determinable)",
                            top(&found.chunk_size, 3, &chunk),
                        );
                    }
                }
            } else {
                s.count(
                    "no chunk size claimed (unchunked)",
                    found.chunk_size.is_empty(),
                );
            }
            s.count(
                "no nonce reuse claimed (none planted)",
                !found.notes.iter().any(|n| n.contains("reused nonce")),
            );
        }
    }
    s.print("siblings");
    println!("  slowest hints: {slowest:.3} s");
}

/// A 50 MB client of random bytes with tables planted near the end, and a 1.5 MB reference alignment.
#[test]
#[ignore = "speed run; use --release"]
fn timings() {
    let mut x = 0x2545_F491_4F6C_DD1Du64;
    let mut client: Vec<u8> = (0..50 << 20)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();
    let te: Vec<u8> = super::tables::BLOWFISH_P
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let at = client.len() - 4096;
    client[at..at + te.len()].copy_from_slice(&te);
    let start = Instant::now();
    let found = ClientScan { client: &client }.found(&client[..4096]);
    println!(
        "50 MB client scan: {:.3} s, top cipher {:?}",
        start.elapsed().as_secs_f64(),
        found.ciphers.first().map(|c| c.value)
    );

    let reference: Vec<u8> = client[..1_500_000].iter().map(|b| b & 0x3f).collect();
    let target: Vec<u8> = client[2_000_000..3_500_000].to_vec();
    let start = Instant::now();
    let _ = Reference {
        plain: &reference,
        path: None,
    }
    .found(&target);
    let hints = start.elapsed().as_secs_f64();
    let start = Instant::now();
    let _ = align(&target, &reference);
    println!(
        "1.5 MB reference hints: {hints:.3} s, align: {:.3} s",
        start.elapsed().as_secs_f64()
    );
}
