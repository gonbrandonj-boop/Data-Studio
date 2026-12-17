//! Index layouts the language reaches without a construct of its own: names stored as their hash (through a script
//! layer) and a data.saf laid out in another order, with gaps and alignment (read at the offsets the index states).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::doc::{Context, RecipeDoc};
use crate::sah::{Saf, Sah, build};

/// Where the root folder starts: `SAH`, the version, the count and 40 reserved bytes.
const TREE: usize = 51;

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

/// `plain`'s tree walked: each file name (NUL included) given to `name`, which writes it as stored; all else copied.
fn rename_files(plain: &[u8], name: &mut dyn FnMut(&[u8], &mut Vec<u8>)) -> Vec<u8> {
    let mut out = plain[..TREE].to_vec();
    let mut at = TREE;
    let mut pending = vec![1usize];
    while let Some(top) = pending.last_mut() {
        if *top == 0 {
            pending.pop();
            continue;
        }
        *top -= 1;
        let n = u32_at(plain, at);
        out.extend(&plain[at..at + 8 + n]);
        let files = u32_at(plain, at + 4 + n);
        at += 8 + n;
        for _ in 0..files {
            let n = u32_at(plain, at);
            name(&plain[at + 4..at + 4 + n], &mut out);
            out.extend(&plain[at + 4 + n..at + 20 + n]);
            at += 20 + n;
        }
        out.extend(&plain[at..at + 4]);
        pending.push(u32_at(plain, at));
        at += 4;
    }
    out.extend(&plain[at..]);
    out
}

/// A Rhai script that reads an index whose file names are stored as a 4-byte hash: each opens as the hash's 8 hex
/// digits (and a NUL), and is written back as the 4 bytes it was. A name that is not a hash's digits (a renamed or
/// new file) cannot be stored: the save is refused, as the hash function is the server's.
const HASHED_NAMES: &str = r#"
fn hex(h) {
    let d = bytes("0123456789abcdef");
    let o = bytes(0);
    for i in 0..len(h) { let b = get(h, i); append(o, get(d, b >> 4)); append(o, get(d, b & 15)); }
    o
}
fn nibble(c) {
    if c >= 48 && c <= 57 { return c - 48; }
    if c >= 97 && c <= 102 { return c - 87; }
    fail("a name stored as its hash is its 8 hex digits: renamed or new files cannot be saved");
}
fn walk(a, hashed) {
    let out = slice(a, 0, 51);
    let pos = 51;
    // Folders still to read at each depth, a u32 each (the sandbox has no arrays).
    let pending = bytes(4);
    set_u32_le(pending, 0, 1);
    while len(pending) > 0 {
        let top = len(pending) - 4;
        let left = get_u32_le(pending, top);
        if left == 0 { pending = slice(pending, 0, top); continue; }
        set_u32_le(pending, top, left - 1);
        let n = get_u32_le(a, pos);
        append(out, slice(a, pos, 8 + n));
        let files = get_u32_le(a, pos + 4 + n);
        pos += 8 + n;
        for i in 0..files {
            let n = get_u32_le(a, pos);
            let len = bytes(4);
            if hashed {
                if n != 4 { fail("a stored name is not a 4-byte hash"); }
                set_u32_le(len, 0, 9);
                append(out, len);
                append(out, hex(slice(a, pos + 4, 4)));
                append(out, 0);
            } else {
                if n != 9 || get(a, pos + 12) != 0 { fail("a name stored as its hash is its 8 hex digits: renamed or new files cannot be saved"); }
                set_u32_le(len, 0, 4);
                append(out, len);
                for j in 0..4 {
                    append(out, nibble(get(a, pos + 4 + 2 * j)) * 16 + nibble(get(a, pos + 5 + 2 * j)));
                }
            }
            append(out, slice(a, pos + 4 + n, 16));
            pos += 20 + n;
        }
        append(out, slice(a, pos, 4));
        append(pending, slice(a, pos, 4));
        pos += 4;
    }
    append(out, slice(a, pos, len(a) - pos));
    out
}
fn decode(level) { output(walk(archive_bytes(0, archive_len()), true)); }
fn encode(level) { output(walk(input_bytes(0, input_len()), false)); }
"#;

/// An index that stores each file's name as its hash opens through a script layer: names show as the hash's digits,
/// a save keeps the stored name bytes, and a renamed file is refused.
#[test]
fn an_index_of_hashed_names_opens_through_a_script() {
    let paths: Vec<(Vec<u8>, u64)> = [&b"a.txt"[..], b"d\\b.txt", b"d\\e\\c.txt", b"f.txt"]
        .iter()
        .map(|p| (p.to_vec(), 10))
        .collect();
    let plain = build::of_files(&paths, false).unwrap().to_bytes().unwrap();
    let hash = |n: &[u8]| super::steps::fnv1a32(&n[..n.len() - 1]).to_le_bytes();
    let stored = rename_files(&plain, &mut |n, out| {
        out.extend(4u32.to_le_bytes());
        out.extend(hash(n));
    });
    let layer = serde_json::json!({"kind": "script", "lang": "rhai", "source": HASHED_NAMES});
    let d = RecipeDoc::from_json(
        format!(r#"{{"format":"sah-recipe","version":1,"layers":[{layer}]}}"#).as_bytes(),
    )
    .unwrap();
    let roles: Vec<(String, Zeroizing<Vec<u8>>)> = Vec::new();
    let c = Context {
        scripts: true,
        ..Context::new(&roles, "data.sah")
    };
    let opened = d.decrypt(&stored, &c).unwrap();
    let index = Sah::parse(&opened.plain).unwrap();
    let names: Vec<Vec<u8>> = index
        .files()
        .iter()
        .map(|(_, f)| f.name[..f.name.len() - 1].to_vec())
        .collect();
    let want: Vec<Vec<u8>> = ["a.txt", "b.txt", "c.txt", "f.txt"]
        .iter()
        .map(|n| hex::encode(hash(format!("{n}\0").as_bytes())).into_bytes())
        .collect();
    let (mut got, mut want) = (names, want);
    got.sort();
    want.sort();
    assert_eq!(got, want);
    // Written back as it was stored.
    let again = d.encrypt(&opened.plain, &c, &opened.kept).unwrap();
    assert_eq!(again, stored);
    // A file renamed in the open index: its name cannot be stored as the server's hash.
    let renamed = rename_files(&opened.plain, &mut |n, out| {
        let n = if n.starts_with(&hex::encode(hash(b"a.txt\0")).into_bytes()) {
            &b"a.txt\0"[..]
        } else {
            n
        };
        out.extend((n.len() as u32).to_le_bytes());
        out.extend(n);
    });
    let refused = d.encrypt(&renamed, &c, &opened.kept).unwrap_err();
    assert!(refused.contains("renamed or new files"), "{refused}");
}

/// A data.saf laid out anew: its files in another order than the index lists them, with gaps of other bytes between
/// them and each at a 512-byte boundary. Each entry opens through its recipe at the offset the index states (its
/// key from that offset), whatever lies around it.
#[test]
fn a_re_laid_data_saf_opens_at_the_offsets_its_index_states() {
    let dir = tempfile::tempdir().unwrap();
    let bodies: Vec<Vec<u8>> = (0..3u8)
        .map(|i| vec![b'a' + i; 100 + usize::from(i) * 300])
        .collect();
    let paths: Vec<(Vec<u8>, u64)> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| (format!("f{i}.bin").into_bytes(), b.len() as u64))
        .collect();
    let plain = build::of_files(&paths, false).unwrap().to_bytes().unwrap();
    // Stored in reverse order, a 512-byte boundary each, with filler between.
    let mut saf = vec![0xeeu8; 37];
    let mut offsets = [0u64; 3];
    for i in (0..3).rev() {
        saf.resize(saf.len().next_multiple_of(512) + 512, 0xcc);
        let at = saf.len() as u64;
        offsets[i] = at;
        let key = at.to_le_bytes();
        saf.extend(bodies[i].iter().enumerate().map(|(j, b)| b ^ key[j % 8]));
        saf.extend([0xdd; 29]);
    }
    // Each record's offset set to where its file now lies (records follow the root's name and count).
    let mut index = plain;
    let mut at = TREE + 8 + u32_at(&index, TREE);
    for offset in offsets {
        let len = u32_at(&index, at);
        index[at + 4 + len..at + 12 + len].copy_from_slice(&offset.to_le_bytes());
        at += 20 + len;
    }
    std::fs::write(dir.path().join("data.saf"), &saf).unwrap();
    let key = crate::sah::saf_crypt_tests::key(
        "entry",
        r#"{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"entryOffset","form":"u64le"}}]}"#,
    );
    let keys = vec![key];
    let sah = Sah::parse_with_keys(&index, &keys).unwrap();
    let mut file = Saf::open(&dir.path().join("data.saf")).unwrap();
    file.attach(&sah, &keys).unwrap();
    for (path, f) in sah.files() {
        let i = usize::from(path[1] - b'0');
        assert_eq!(f.offset, offsets[i]);
        assert_eq!(file.read(f.offset, f.size).unwrap(), bodies[i]);
    }
}
