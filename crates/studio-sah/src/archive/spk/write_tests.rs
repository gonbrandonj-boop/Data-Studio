//! A changed copy of a `data.spk`, on files made here in the layout a real one has (`write.rs`), and on a real one
//! when `STUDIO_SPK` names it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::archive::ClientArchive;

use super::super::test_support::{PIECES_OF, UNEXPLAINED, keys, noise, real_like};

const ITEMS: &[u8] = br"data\Item\Item.SData";
const SKILLS: &[u8] = br"data\Character\Skill.SData";
const TEXT: &[u8] = br"data\Readme.txt";
const SOUND: &[u8] = br"data\Sound\Wind.wav";
const NEW: &[u8] = br"data\Item\New.SData";

/// A source with two short files, one long text kept in pieces and one file left out of the test's names.
fn source(dir: &Path, keys: &SpkKeys) -> (std::path::PathBuf, Vec<u8>) {
    let long = "a line of a long text that is kept in pieces\n".repeat(40);
    let made = real_like(
        keys,
        &[
            (ITEMS, b"the items"),
            (SKILLS, b"the skills"),
            (TEXT, long.as_bytes()),
            (SOUND, &noise(300)),
        ],
    );
    let path = dir.join("data.spk");
    std::fs::write(&path, &made).unwrap();
    (path, made)
}

fn put(name: &[u8], bytes: &[u8]) -> SpkChange {
    SpkChange {
        name: name.to_vec(),
        put: Some(SpkPut::Bytes(bytes.to_vec())),
    }
}

fn copy(
    source: &Path,
    dest: &Path,
    sets: &[SpkKeys],
    changes: &[SpkChange],
    whole: bool,
) -> Result<Option<SpkSaved>> {
    let job = SpkCopy {
        source,
        dest,
        sets,
        changes,
        whole_above_piece: whole,
    };
    save_spk_copy(&job, &AtomicBool::new(false), |_, _, _| ())
}

/// Every file of the `data.spk` at `path` by its name, read through the client it opens as.
fn files(path: &Path, keys: &SpkKeys) -> Vec<(Vec<u8>, Vec<u8>)> {
    let known: Vec<(Vec<u8>, u32)> = [ITEMS, SKILLS, TEXT, SOUND, NEW]
        .iter()
        .map(|n| (n.to_vec(), 1))
        .collect();
    let pack = ClientArchive::from_spk(path, keys, &known).unwrap();
    let mut out: Vec<(Vec<u8>, Vec<u8>)> = (0..pack.entries().len())
        .map(|i| (pack.entries()[i].name.clone(), pack.read_entry(i).unwrap()))
        .collect();
    out.sort();
    out
}

fn left_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_copy_holds_the_changes_and_keeps_every_other_byte_where_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(1);
    let (path, made) = source(dir.path(), &k);
    let dest = dir.path().join("copy.spk");
    let changes = [
        put(ITEMS, b"the items, changed"),
        put(NEW, b"a new table"),
        SpkChange {
            name: SKILLS.to_vec(),
            put: None,
        },
    ];
    let saved = copy(&path, &dest, std::slice::from_ref(&k), &changes, false)
        .unwrap()
        .unwrap();
    assert_eq!(
        (saved.replaced, saved.added, saved.removed, saved.files),
        (1, 1, 1, 4)
    );
    assert!(saved.whole_above_piece.is_empty() && saved.left_behind > 0);
    // The source is as it was, and nothing but the two files is in the folder.
    assert_eq!(std::fs::read(&path).unwrap(), made);
    assert_eq!(left_in(dir.path()), ["copy.spk", "data.spk"]);

    let long = "a line of a long text that is kept in pieces\n".repeat(40);
    let read = files(&dest, &k);
    let want: Vec<(Vec<u8>, Vec<u8>)> = vec![
        (ITEMS.to_vec(), b"the items, changed".to_vec()),
        (NEW.to_vec(), b"a new table".to_vec()),
        (TEXT.to_vec(), long.into_bytes()),
        (SOUND.to_vec(), noise(300)),
    ];
    let mut want = want;
    want.sort();
    assert_eq!(read, want);

    // Byte for byte: the source's files where they lay, its piece table after the new files, the 16 bytes no one
    // explains, the piece size and count; and the trailer's MAC is of every byte before it.
    let out = std::fs::read(&dest).unwrap();
    assert_eq!(out.len() as u64, saved.bytes);
    let source_table_at = u64_at(&made, 100) as usize;
    assert_eq!(out[HEADER..source_table_at], made[HEADER..source_table_at]);
    let (table_at, index_at) = (u64_at(&out, 100) as usize, u64_at(&out, 8) as usize);
    assert!(table_at > source_table_at);
    assert_eq!(
        out[table_at..index_at],
        made[source_table_at..u64_at(&made, 8) as usize]
    );
    assert_eq!(out[84..100], UNEXPLAINED);
    assert_eq!(
        (out[36..40].to_vec(), out[108..128].to_vec()),
        (made[36..40].to_vec(), made[108..128].to_vec())
    );
    let body = out.len() - TRAILER;
    let mut mac = hmac(&k.header[..]).unwrap();
    mac.update(&out[..body]);
    assert_eq!(out[body + 16..body + 48], mac.finalize().into_bytes()[..]);
    assert_eq!(
        (
            &out[body..body + 4],
            &out[body + 8..body + 16],
            &out[body + 48..]
        ),
        (&TRAILER_MAGIC[..], &[0u8; 8][..], &[0u8; 16][..])
    );

    // A new file's record is as a real whole file's: its packed size twice, no piece, zero to its end; a kept
    // file's record is the source's own.
    let record = |file: &[u8], name: &[u8]| -> [u8; RECORD] {
        let (at, packed, plain) = (
            u64_at(file, 8) as usize,
            u64_at(file, 16) as usize,
            u64_at(file, 24),
        );
        let mut index = file[at..at + packed].to_vec();
        assert!(gcm_open(
            &k.index,
            &arr(file, 40),
            &mut index,
            &arr(file, 52)
        ));
        let index = unzstd(&index, plain).unwrap();
        let hash = k.hash(name);
        let all = index.as_chunks::<RECORD>().0;
        assert!(
            all.windows(2).all(|w| u64_at(&w[0], 0) < u64_at(&w[1], 0)),
            "the index is in the order of its hashes"
        );
        *all.iter().find(|r| u64_at(*r, 0) == hash).unwrap()
    };
    let new = record(&out, NEW);
    assert_eq!(u64_at(&new, 16), u64_at(&new, 24));
    assert_eq!(
        (u32_at(&new, 40), u32_at(&new, 44), u32_at(&new, 76)),
        (WHOLE, u32::MAX, 0)
    );
    assert_eq!(new[80..], [0u8; 16]);
    assert!(u64_at(&new, 8) as usize >= source_table_at);
    assert_eq!(record(&out, TEXT), record(&made, TEXT));
    assert_eq!(record(&out, SOUND), record(&made, SOUND));

    // A copy is a data.spk like any other: a copy of the copy takes a change too.
    let second = dir.path().join("second.spk");
    let again = copy(
        &dest,
        &second,
        std::slice::from_ref(&k),
        &[put(NEW, b"changed again")],
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!((again.replaced, again.added, again.files), (1, 0, 4));
    assert!(files(&second, &k).contains(&(NEW.to_vec(), b"changed again".to_vec())));
}

#[test]
fn a_file_that_packs_above_the_piece_size_is_refused_or_kept_whole_as_asked() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(2);
    let (path, _) = source(dir.path(), &k);
    let dest = dir.path().join("copy.spk");
    let big = noise(500);
    let changes = [put(ITEMS, &big), put(SKILLS, b"small")];
    let refused = copy(&path, &dest, std::slice::from_ref(&k), &changes, false)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("1 of the changed files pack to more than 64 bytes"),
        "{refused}"
    );
    assert!(
        refused.contains(r"data\Item\Item.SData") && refused.contains("nothing was saved"),
        "{refused}"
    );
    assert_eq!(left_in(dir.path()), ["data.spk"]);

    let saved = copy(&path, &dest, std::slice::from_ref(&k), &changes, true)
        .unwrap()
        .unwrap();
    assert_eq!(saved.whole_above_piece, [ITEMS.to_vec()]);
    let read = files(&dest, &k);
    assert!(
        read.contains(&(ITEMS.to_vec(), big))
            && read.contains(&(SKILLS.to_vec(), b"small".to_vec()))
    );
}

#[test]
fn a_change_from_a_file_is_read_when_the_copy_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(3);
    let (path, _) = source(dir.path(), &k);
    let from = dir.path().join("Item.SData");
    std::fs::write(&from, b"from a file").unwrap();
    let dest = dir.path().join("out").join("data.spk");
    std::fs::create_dir(dest.parent().unwrap()).unwrap();
    // Named as a folder names it: lower case, without `data\` before it.
    let changes = [SpkChange {
        name: br"item\item.sdata".to_vec(),
        put: Some(SpkPut::File(from)),
    }];
    let saved = copy(&path, &dest, std::slice::from_ref(&k), &changes, false)
        .unwrap()
        .unwrap();
    assert_eq!((saved.replaced, saved.added), (1, 0));
    assert!(files(&dest, &k).contains(&(ITEMS.to_vec(), b"from a file".to_vec())));
    let gone = [SpkChange {
        name: ITEMS.to_vec(),
        put: Some(SpkPut::File(dir.path().join("none"))),
    }];
    assert!(
        copy(
            &path,
            &dir.path().join("x.spk"),
            std::slice::from_ref(&k),
            &gone,
            false
        )
        .is_err()
    );
    assert!(!dir.path().join("x.spk").exists());
}

/// A file the reader could not name is changed under the name the reader gave it: its hash.
#[test]
fn a_file_without_a_name_is_changed_by_its_hash() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(6);
    let (path, _) = source(dir.path(), &k);
    assert_eq!(spk_piece_size(&path).unwrap(), PIECES_OF as u64);
    // The reader knows no name for the sound: it lists it as `unnamed\<hash>`.
    let known: Vec<(Vec<u8>, u32)> = vec![(ITEMS.to_vec(), 1)];
    let listed = |p: &Path| -> Vec<Vec<u8>> {
        let pack = ClientArchive::from_spk(p, &k, &known).unwrap();
        pack.entries()
            .iter()
            .map(|e| e.name.clone())
            .filter(|n| n.starts_with(b"unnamed"))
            .collect()
    };
    let sound = format!("unnamed\\{:016x}", k.hash(SOUND)).into_bytes();
    assert!(listed(&path).contains(&sound));
    let dest = dir.path().join("copy.spk");
    let upper = [&b"DATA\\"[..], &sound.to_ascii_uppercase()].concat();
    let saved = copy(
        &path,
        &dest,
        std::slice::from_ref(&k),
        &[put(&upper, b"a new sound")],
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!((saved.replaced, saved.added, saved.files), (1, 0, 4));
    assert!(files(&dest, &k).contains(&(SOUND.to_vec(), b"a new sound".to_vec())));
    // The open client finds the file by its real name and by the name it lists it under: the same place.
    let pack = ClientArchive::from_spk(&path, &k, &known).unwrap();
    let place = pack.spk_place_of(SOUND).unwrap();
    assert_eq!(pack.spk_place_of(&sound), Some(place));
    assert_eq!(pack.spk_place_of(br"sound\WIND.wav"), Some(place));
    assert!(
        pack.entries()
            .iter()
            .any(|e| e.offset == place && e.name == sound)
    );
    assert_ne!(pack.spk_place_of(ITEMS), Some(place));
    drop(pack);
    // Not 16 hex digits: a name like any other, so a new file.
    let saved = copy(
        &path,
        &dest,
        std::slice::from_ref(&k),
        &[put(br"unnamed\xyz", b"x")],
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!((saved.replaced, saved.added), (0, 1));
}

#[test]
fn what_a_copy_cannot_be_made_of_is_refused_with_nothing_left() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(4);
    let (path, made) = source(dir.path(), &k);
    let dest = dir.path().join("copy.spk");
    let one = [put(ITEMS, b"x")];
    let sets = std::slice::from_ref(&k);
    let said = |r: Result<Option<SpkSaved>>| r.unwrap_err().to_string();

    // Never in place, however the same file is named.
    for same in [
        path.clone(),
        dir.path().join("DATA.SPK"),
        dir.path().join(".").join("data.spk"),
    ] {
        let refused = said(copy(&path, &same, sets, &one, false));
        assert!(refused.contains("never changed in place"), "{refused}");
    }
    let refused = said(copy(
        &path,
        &dest,
        sets,
        &[put(ITEMS, b"x"), put(br"item\ITEM.sdata", b"y")],
        false,
    ));
    assert!(refused.contains("changed twice"), "{refused}");
    let refused = said(copy(
        &path,
        &dest,
        sets,
        &[SpkChange {
            name: NEW.to_vec(),
            put: None,
        }],
        false,
    ));
    assert!(refused.contains("is not in this data.spk"), "{refused}");
    let other = copy(&path, &dest, &[keys(9)], &one, false).unwrap_err();
    assert!(matches!(other, FormatError::Key(_)), "{other}");
    // The second set fits: the copy is made with it.
    assert!(
        copy(&path, &dest, &[keys(9), keys(4)], &one, false)
            .unwrap()
            .is_some()
    );
    std::fs::remove_file(&dest).unwrap();

    // A source whose bytes its own seal does not fit, and one that does not end as a real one does.
    let mut damaged = made.clone();
    damaged[HEADER + 3] ^= 1;
    let bad = dir.path().join("damaged.spk");
    std::fs::write(&bad, &damaged).unwrap();
    let refused = said(copy(&bad, &dest, sets, &one, false));
    assert!(
        refused.contains("own seal does not fit its bytes"),
        "{refused}"
    );
    let short = dir.path().join("short.spk");
    std::fs::write(&short, &made[..made.len() - TRAILER]).unwrap();
    let refused = said(copy(&short, &dest, sets, &one, false));
    assert!(
        refused.contains("not laid out as the ones the studio has seen"),
        "{refused}"
    );
    std::fs::write(&short, [&made[..], &[0u8; 8][..]].concat()).unwrap();
    assert!(said(copy(&short, &dest, sets, &one, false)).contains("not laid out"));

    // Stopped: no copy, no part file.
    let job = SpkCopy {
        source: &path,
        dest: &dest,
        sets,
        changes: &one,
        whole_above_piece: false,
    };
    assert_eq!(
        save_spk_copy(&job, &AtomicBool::new(true), |_, _, _| ()).unwrap(),
        None
    );
    assert_eq!(
        left_in(dir.path()),
        ["damaged.spk", "data.spk", "short.spk"]
    );
    assert_eq!(std::fs::read(&path).unwrap(), made);
}

#[test]
fn a_copy_replaces_an_older_copy_and_tells_how_far_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let k = keys(5);
    let (path, _) = source(dir.path(), &k);
    let dest = dir.path().join("copy.spk");
    std::fs::write(&dest, b"an older copy").unwrap();
    let job = SpkCopy {
        source: &path,
        dest: &dest,
        sets: std::slice::from_ref(&k),
        changes: &[put(ITEMS, b"x")],
        whole_above_piece: false,
    };
    let mut steps = Vec::new();
    let saved = save_spk_copy(&job, &AtomicBool::new(false), |step, done, total| {
        steps.push((step, done, total))
    })
    .unwrap()
    .unwrap();
    assert!(files(&dest, &k).contains(&(ITEMS.to_vec(), b"x".to_vec())));
    assert_eq!(steps.first(), Some(&(SpkStep::Packing, 0, 1)));
    assert!(
        steps.contains(&(
            SpkStep::Writing,
            saved.bytes
                - TRAILER as u64
                - (u64_at(&std::fs::read(&dest).unwrap(), 16))
                - (saved.bytes
                    - TRAILER as u64
                    - u64_at(&std::fs::read(&dest).unwrap(), 16)
                    - u64_at(&std::fs::read(&dest).unwrap(), 100)),
            saved.bytes
        )),
        "{steps:?}"
    );
    assert_eq!(
        steps.last().map(|s| (s.0, s.1 == s.2)),
        Some((SpkStep::Checking, true))
    );
}

/// The real `data.spk` of `STUDIO_SPK` and the keys it opens with (`STUDIO_SPK_KEY`, else the built-in ones).
fn real() -> (std::path::PathBuf, SpkKeys) {
    let path = std::env::var_os("STUDIO_SPK").expect("STUDIO_SPK names a real data.spk");
    let keys = std::env::var_os("STUDIO_SPK_KEY").map_or_else(SpkKeys::built_in, |k| {
        SpkKeys::read_file(Path::new(&k)).unwrap()
    });
    (path.into(), keys)
}

/// Real: everything a copy writes is what a real `data.spk` holds in that place. Only read.
#[test]
#[ignore = "needs a real data.spk"]
fn a_real_spk_is_laid_out_as_a_copy_writes_it() {
    let (path, keys) = real();
    let source = Source::open(&path, std::slice::from_ref(&keys)).unwrap();
    let head = &source.head;
    let piece_size = u64::from(u32_at(head, 36));
    assert_eq!(head[112..128], [0u8; 16]);
    assert_eq!(source.trailer[8..16], [0u8; 8]);
    assert_eq!(source.trailer[48..], [0u8; 16]);

    // The records: sorted by hash (the map is, and holds as many as the header counts), each as a copy writes one.
    assert_eq!(source.records.len(), u32_at(head, 32) as usize);
    let mut spans: Vec<(u64, u64)> = Vec::new();
    let (mut whole, mut split) = (0, 0);
    for r in source.records.values() {
        assert_eq!(u64_at(r, 16), u64_at(r, 24), "the packed size twice");
        assert_eq!(r[80..], [0u8; 16]);
        match u32_at(r, 40) {
            WHOLE => {
                whole += 1;
                assert!(u64_at(r, 16) <= piece_size);
                assert_eq!((u32_at(r, 44), u32_at(r, 76)), (u32::MAX, 0));
                spans.push((u64_at(r, 8), u64_at(r, 16)));
            }
            SPLIT => {
                split += 1;
                assert!(u64_at(r, 16) > piece_size);
                assert_eq!(r[48..76], [0u8; 28], "no nonce and no tag of its own");
            }
            other => assert_eq!(other, NO_DATA),
        }
    }
    for p in source.table.as_chunks::<PIECE>().0 {
        assert_eq!(u32_at(p, 8), u32_at(p, 12), "a piece's size twice");
        assert!(u64::from(u32_at(p, 8)) <= piece_size);
        spans.push((u64_at(p, 0), u64::from(u32_at(p, 8))));
    }
    // The files fill the bytes between the header and the piece table, with nothing between them.
    spans.sort_unstable();
    let mut at = HEADER as u64;
    for (place, size) in spans {
        assert_eq!(place, at);
        at += size;
    }
    assert_eq!(at, source.table_at);

    // The trailer's MAC is of every byte before it.
    let mut mac = hmac(&keys.header[..]).unwrap();
    let body = source.table_at + source.table.len() as u64 + source.sealed_index.len() as u64;
    let (mut done, mut buf) = (0u64, vec![0u8; CHUNK]);
    while done < body {
        let n = (body - done).min(CHUNK as u64) as usize;
        read_exact_at(&source.file, done, &mut buf[..n]).unwrap();
        mac.update(&buf[..n]);
        done += n as u64;
    }
    assert_eq!(mac.finalize().into_bytes()[..], source.trailer[TRAILER_MAC]);

    // The studio's zstd gives the packed bytes back: the index at its level, files at theirs, whole and in pieces.
    let mut index = source.sealed_index.clone();
    assert!(gcm_open(
        &keys.index,
        &arr(head, 40),
        &mut index,
        &arr(head, 52)
    ));
    let plain_index: Vec<u8> = source.records.values().flatten().copied().collect();
    assert!(
        zstd::bulk::compress(&plain_index, INDEX_LEVEL).unwrap() == index,
        "the index at level {INDEX_LEVEL}"
    );
    let spk = Spk::open(
        &path,
        &keys,
        super::super::super::client::hold(&path).unwrap(),
    )
    .unwrap();
    let (mut same, mut tried) = (0, 0);
    for r in spk
        .records
        .iter()
        .filter(|r| r.flags == WHOLE && r.plain > 0)
        .step_by(40)
    {
        let mut sealed = spk.bytes(r.offset, r.packed).unwrap();
        assert!(gcm_open(&spk.content, &r.nonce, &mut sealed, &r.tag));
        let plain = unzstd(&sealed, r.plain).unwrap();
        tried += 1;
        same += usize::from(zstd::bulk::compress(&plain, FILE_LEVEL).unwrap() == sealed);
    }
    let (mut same_split, mut tried_split) = (0, 0);
    for r in spk.records.iter().filter(|r| r.flags == SPLIT).step_by(25) {
        let first = r.first_piece as usize;
        let stream: Vec<u8> = (first..first + r.pieces as usize)
            .flat_map(|i| spk.piece(i).unwrap())
            .collect();
        let sizes: Vec<u32> = (first..first + r.pieces as usize)
            .map(|i| spk.pieces[i].1)
            .collect();
        assert!(
            sizes[..sizes.len() - 1]
                .iter()
                .all(|s| u64::from(*s) == piece_size),
            "every piece but the last is full"
        );
        let plain = unzstd(&stream, r.plain).unwrap();
        tried_split += 1;
        same_split += usize::from(zstd::bulk::compress(&plain, FILE_LEVEL).unwrap() == stream);
    }
    println!(
        "{whole} whole, {split} in pieces; level {FILE_LEVEL} gives the packed bytes of {same} of {tried} whole files and {same_split} of {tried_split} files in pieces"
    );
    assert!(same * 100 >= tried * 95 && same_split * 100 >= tried_split * 95);
}

/// Real: a copy with a table changed (kept whole above the piece size), a small file changed and a file added reads
/// back file for file: the three as given, every other as the source has it. The source is only read; the copy goes
/// to `STUDIO_SPK_COPY` (a path for it, kept) or to a temporary folder.
#[test]
#[ignore = "needs a real data.spk and room for a copy of it"]
fn a_real_spk_saves_a_changed_copy_that_reads_back() {
    let (path, keys) = real();
    let dir = tempfile::tempdir().unwrap();
    let dest =
        std::env::var_os("STUDIO_SPK_COPY").map_or_else(|| dir.path().join("data.spk"), Into::into);
    let before = ClientArchive::from_spk(&path, &keys, &[]).unwrap();
    let at = |pack: &ClientArchive, name: &[u8]| {
        pack.entries()
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(name))
    };
    let table: &[u8] = br"item\item.sdata";
    let small = before
        .entries()
        .iter()
        .find(|e| e.name.ends_with(b".txt") && e.size < 2000)
        .unwrap()
        .name
        .clone();
    let mut items = before.read_entry(at(&before, table).unwrap()).unwrap();
    let last = items.len() - 1;
    items[last] ^= 1;
    let changes = [
        put(table, &items),
        put(&small, b"a small file, changed"),
        put(
            br"studio\added by a copy.txt",
            b"a file the source does not have",
        ),
    ];
    let job = SpkCopy {
        source: &path,
        dest: &dest,
        sets: std::slice::from_ref(&keys),
        changes: &changes,
        whole_above_piece: true,
    };
    let started = std::time::Instant::now();
    let saved = save_spk_copy(&job, &AtomicBool::new(false), |_, _, _| ())
        .unwrap()
        .unwrap();
    println!("saved in {:?}: {saved:?}", started.elapsed());
    assert_eq!((saved.replaced, saved.added, saved.removed), (2, 1, 0));
    assert_eq!(saved.whole_above_piece, [table.to_vec()]);

    let known = vec![(br"studio\added by a copy.txt".to_vec(), 1)];
    let after = ClientArchive::from_spk(&dest, &keys, &known).unwrap();
    assert_eq!(after.entries().len(), before.entries().len() + 1);
    let mut compared = 0;
    for (i, e) in before.entries().iter().enumerate() {
        let there = at(&after, &e.name).unwrap();
        let (was, is) = (
            before.read_entry(i).unwrap(),
            after.read_entry(there).unwrap(),
        );
        if e.name.eq_ignore_ascii_case(table) {
            assert!(is == items);
        } else if e.name == small {
            assert_eq!(is, b"a small file, changed");
        } else {
            assert!(was == is, "{}", String::from_utf8_lossy(&e.name));
            compared += 1;
        }
    }
    let added = at(&after, br"studio\added by a copy.txt").unwrap();
    assert_eq!(
        after.read_entry(added).unwrap(),
        b"a file the source does not have"
    );
    println!("{compared} files the same in both, read from each");
}
