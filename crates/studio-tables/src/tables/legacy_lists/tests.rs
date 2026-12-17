//! The cloak lists through the built-in layout: a `.CTL` of 24 names and one of 28, an emblem list
//! and a cloak profile open and save unchanged, byte for byte; one edit changes only its bytes; what the client refuses
//! is refused in its words; and mutated files never panic, and every one that opens saves unchanged.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::fb::{Table, Value, Vector};
use crate::sdata::fields::{bytes_of, int_of, set_bytes, set_int, tables_mut, tables_of};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::{LayoutStore, TableDocument, raw_file};

fn open(extension: &str, bytes: &[u8], store: &LayoutStore) -> crate::Result<TableDocument> {
    // An emblem list's `.dat` is one under `cloak\emblem\` only.
    let path = format!(r"cloak\emblem\list.{extension}");
    let schema_id = raw_file::schema_of_path(&path).expect("a cloak list's extension");
    let table = raw_file::open(schema_id, bytes, LAYOUT, store)?;
    TableDocument::decode(&table, store)
}

/// A stored name record of `size` bytes: the name, its end, then what an older tool left after it.
fn record(name: &str, size: usize, left: u8) -> Vec<u8> {
    let mut r = name.as_bytes().to_vec();
    r.push(0);
    r.resize(size, left);
    r
}

/// A `.CTL` of `count` names, as the real clients hold them (24 in Episodes 4 to 6, 28 in 8), and `after` bytes.
fn ctl(count: usize, after: &[u8]) -> Vec<u8> {
    let mut out = (count as i32).to_le_bytes().to_vec();
    for i in 0..count {
        out.extend(record(&format!("cloth_{i:02}.dds"), 256, 0xCD));
    }
    out.extend(after);
    out
}

fn names(doc: &TableDocument) -> Vec<String> {
    let rows = tables_of(&doc.schema, &doc.root, "names").unwrap();
    let name = |r: &Table| String::from_utf8(bytes_of(&doc.schema, r, "bytes").unwrap()).unwrap();
    rows.iter().map(name).collect()
}

fn rename(doc: &mut TableDocument, list: &str, field: &str, i: usize, name: &str) {
    let schema = doc.schema.clone();
    let rows = tables_mut(&schema, &mut doc.root, list).unwrap();
    set_bytes(&schema, &mut rows[i], field, name.as_bytes()).unwrap();
}

/// The rows of the root's list `list`, to add or remove one.
fn rows_mut<'a>(doc: &'a mut TableDocument, list: &str) -> &'a mut Vec<Table> {
    let at = doc
        .schema
        .object(doc.root.object)
        .unwrap()
        .field_index(list)
        .unwrap();
    match &mut doc.root.fields[at] {
        Some(Value::Vector(Vector::Tables(rows))) => rows,
        _ => panic!("{list} is no list of rows"),
    }
}

/// The places where `a` and `b` differ (same length).
fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

#[test]
fn a_ctl_of_24_names_opens_and_saves_unchanged() {
    let store = store().unwrap();
    let bytes = ctl(24, &[]);
    let doc = open("CTL", &bytes, &store).unwrap();
    let read = names(&doc);
    assert_eq!(read.len(), 24);
    assert_eq!(
        (read[0].as_str(), read[23].as_str()),
        ("cloth_00.dds", "cloth_23.dds")
    );
    assert_eq!(raw_file::write(&doc, &bytes).unwrap(), bytes);
}

#[test]
fn a_ctl_of_28_names_opens_and_saves_unchanged_with_the_bytes_after_its_last() {
    let store = store().unwrap();
    // Episode 8's CLOTH_TEXTHRE_DE.CTL holds 256 bytes after its 28th name.
    let bytes = ctl(28, &record("left_over.dds", 256, 0));
    let doc = open("ctl", &bytes, &store).unwrap();
    assert_eq!(names(&doc).len(), 28);
    assert_eq!(names(&doc)[27], "cloth_27.dds");
    assert_eq!(raw_file::write(&doc, &bytes).unwrap(), bytes);
    let form = raw_file::form_of(*b"CTEX", &bytes).unwrap();
    assert!(form.contains("28 names"), "{form}");
}

#[test]
fn a_name_edited_changes_only_its_bytes_and_keeps_what_follows_its_end() {
    let store = store().unwrap();
    let bytes = ctl(24, &[]);
    let mut doc = open("ctl", &bytes, &store).unwrap();
    rename(&mut doc, "names", "bytes", 3, "cape.dds");
    let out = raw_file::write(&doc, &bytes).unwrap();
    // "cloth_03.dds\0" becomes "cape.dds\0" and the rest of the record stays: 9 bytes at most, all in record 3.
    let at = 4 + 3 * 256;
    let diff = changed(&bytes, &out);
    assert!(
        !diff.is_empty() && diff.iter().all(|&i| (at..at + 9).contains(&i)),
        "{diff:?}"
    );
    assert_eq!(&out[at..at + 9], b"cape.dds\0");
    assert_eq!(names(&open("ctl", &out, &store).unwrap())[3], "cape.dds");
}

#[test]
fn a_name_added_or_removed_writes_the_count_and_keeps_the_rest() {
    let store = store().unwrap();
    let after = record("left_over.dds", 256, 0);
    let bytes = ctl(28, &after);
    let mut doc = open("ctl", &bytes, &store).unwrap();
    let rows = rows_mut(&mut doc, "names");
    let mut new = rows[0].clone();
    new.origin = None;
    rows.push(new);
    let out = raw_file::write(&doc, &bytes).unwrap();
    // The 29th name is written where the bytes after the 28th were: the file keeps its size.
    assert_eq!(out.len(), bytes.len());
    assert_eq!(&out[..4], &29i32.to_le_bytes());
    assert_eq!(
        names(&open("ctl", &out, &store).unwrap())[28],
        "cloth_00.dds"
    );
    // Removed again: the count is 28 and the bytes are as they were but the 29th's name.
    let mut doc = open("ctl", &out, &store).unwrap();
    rows_mut(&mut doc, "names").pop();
    let back = raw_file::write(&doc, &out).unwrap();
    assert_eq!(&back[..4], &28i32.to_le_bytes());
    assert_eq!(back[4..4 + 28 * 256], bytes[4..4 + 28 * 256]);
}

#[test]
fn a_name_the_record_cannot_hold_is_refused() {
    let store = store().unwrap();
    let bytes = ctl(24, &[]);
    for (name, words) in [("x".repeat(257), "256"), ("a\0b".to_owned(), "NUL")] {
        let mut doc = open("ctl", &bytes, &store).unwrap();
        rename(&mut doc, "names", "bytes", 0, &name);
        let why = raw_file::write(&doc, &bytes).unwrap_err().to_string();
        assert!(why.contains("names 0") && why.contains(words), "{why}");
    }
    // A name of all 256 bytes has no end in its record, and the client reads it whole.
    let mut doc = open("ctl", &bytes, &store).unwrap();
    rename(&mut doc, "names", "bytes", 1, &"y".repeat(256));
    let out = raw_file::write(&doc, &bytes).unwrap();
    assert_eq!(
        names(&open("ctl", &out, &store).unwrap())[1],
        "y".repeat(256)
    );
}

#[test]
fn a_ctl_the_client_reads_as_no_names_opens_empty() {
    let store = store().unwrap();
    // Shorter than its count, a count of 0 or less, a count past the file's end.
    for bytes in [
        vec![1, 0],
        (-3i32).to_le_bytes().to_vec(),
        ctl(2, &[])[..300].to_vec(),
    ] {
        let doc = open("ctl", &bytes, &store).unwrap();
        let expected = usize::from(bytes.len() == 300);
        assert_eq!(names(&doc).len(), expected, "{bytes:?}");
        assert_eq!(raw_file::write(&doc, &bytes).unwrap(), bytes);
    }
}

fn emblems(count: i32, names: usize) -> Vec<u8> {
    let mut out = count.to_le_bytes().to_vec();
    for i in 0..names {
        out.extend(record(&format!("Emblem{i:02}.dds"), 0x104, 0xAB));
    }
    out
}

#[test]
fn an_emblem_list_opens_saves_unchanged_and_counts_what_is_added() {
    let store = store().unwrap();
    let bytes = emblems(20, 20);
    let doc = open("dat", &bytes, &store).unwrap();
    assert_eq!(names(&doc).len(), 20);
    assert_eq!(int_of(&doc.schema, &doc.root, "count").unwrap(), 20);
    assert_eq!(raw_file::write(&doc, &bytes).unwrap(), bytes);
    let mut doc = doc;
    rename(&mut doc, "names", "bytes", 19, "Lion.dds");
    let out = raw_file::write(&doc, &bytes).unwrap();
    let at = 4 + 19 * 0x104;
    assert!(
        changed(&bytes, &out)
            .iter()
            .all(|&i| (at..at + 9).contains(&i))
    );
    let rows = rows_mut(&mut doc, "names");
    let mut new = rows[0].clone();
    new.origin = None;
    rows.push(new);
    let out = raw_file::write(&doc, &bytes).unwrap();
    assert_eq!(
        (&out[..4], out.len()),
        (&21i32.to_le_bytes()[..], bytes.len() + 0x104)
    );
}

#[test]
fn an_emblem_list_the_loader_fails_is_refused_in_its_words() {
    let store = store().unwrap();
    for (bytes, words) in [
        (vec![5, 0], "shorter than its 4-byte count"),
        (emblems(0, 1), "count is 0"),
        (emblems(-1, 0), "count is -1"),
    ] {
        let why = open("dat", &bytes, &store).unwrap_err().to_string();
        assert!(why.contains(words), "{why}");
        assert!(raw_file::form_of(*b"EMBL", &bytes).is_err());
    }
    // A count past the file's end reads the names it holds, and keeps the count as written.
    let bytes = emblems(33, 2);
    let doc = open("dat", &bytes, &store).unwrap();
    assert_eq!(names(&doc).len(), 2);
    assert_eq!(raw_file::write(&doc, &bytes).unwrap(), bytes);
}

const CAPE: usize = 0x20C;

fn mesh(id: u32, name: &str) -> Vec<u8> {
    [id.to_le_bytes().to_vec(), record(name, 0x80, 0xEE)].concat()
}

/// A cape's record: its ten numbers, then its other bytes, each `fill` and its place.
fn cape(numbers: [i32; 10], fill: u8) -> Vec<u8> {
    let mut r: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
    r.extend((r.len()..CAPE).map(|i| fill ^ i as u8));
    r
}

/// A cloak profile as the real clients hold them: 3 base meshes, `capes` capes and 24 cloth meshes.
fn profile(capes: usize) -> Vec<u8> {
    let mut out = 3u32.to_le_bytes().to_vec();
    (0..3).for_each(|i| out.extend(mesh(i, &format!("cloak_{i}.3dc"))));
    out.extend((capes as u32).to_le_bytes());
    (0..capes).for_each(|i| {
        out.extend(cape(
            [0, i as i32, 0, 3 * i as i32 % 24, 4, 9, 2, 2, 1, 1],
            i as u8,
        ))
    });
    out.extend(24u32.to_le_bytes());
    (0..24).for_each(|i| out.extend(mesh(100 + i, &format!("static_{i:02}.3dc"))));
    out
}

#[test]
fn a_cloak_profile_opens_with_its_capes_as_rows_and_saves_unchanged() {
    let store = store().unwrap();
    for capes in [24, 27, 28] {
        let bytes = profile(capes);
        let doc = open("pc", &bytes, &store).unwrap();
        let (s, root) = (&doc.schema, &doc.root);
        assert_eq!(tables_of(s, root, "base_meshes").unwrap().len(), 3);
        assert_eq!(tables_of(s, root, "cloth_meshes").unwrap().len(), 24);
        let rows = tables_of(s, root, "capes").unwrap();
        assert_eq!(rows.len(), capes);
        assert_eq!(int_of(s, &rows[5], "texture").unwrap(), 5);
        assert_eq!(int_of(s, &rows[5], "rows").unwrap(), 9);
        assert_eq!(bytes_of(s, &rows[5], "rest").unwrap().len(), CAPE - 40);
        assert_eq!(raw_file::write(&doc, &bytes).unwrap(), bytes, "{capes}");
    }
}

#[test]
fn a_cape_row_pasted_or_edited_changes_only_its_record() {
    let store = store().unwrap();
    let bytes = profile(28);
    let mut doc = open("pc", &bytes, &store).unwrap();
    let schema = doc.schema.clone();
    let capes = tables_mut(&schema, &mut doc.root, "capes").unwrap();
    // Row 1 pasted over row 5: every value of row 5 becomes row 1's, its place stays.
    let mut pasted = capes[1].clone();
    pasted.origin = capes[5].origin.clone();
    capes[5] = pasted;
    let out = raw_file::write(&doc, &bytes).unwrap();
    let first = 4 + 3 * 0x84 + 4;
    let (at, end) = (first + 5 * CAPE, first + 6 * CAPE);
    assert!(
        changed(&bytes, &out)
            .iter()
            .all(|&i| (at..end).contains(&i))
    );
    assert_eq!(out[at..end], bytes[first + CAPE..first + 2 * CAPE]);
    // One number edited: its 4 bytes. -1 is a static mesh of none.
    let mut doc = open("pc", &bytes, &store).unwrap();
    let capes = tables_mut(&schema, &mut doc.root, "capes").unwrap();
    set_int(
        &schema,
        &mut capes[2],
        "static_mesh",
        u64::from(-1i32 as u32),
    )
    .unwrap();
    let out = raw_file::write(&doc, &bytes).unwrap();
    let at = first + 2 * CAPE + 12;
    assert_eq!(changed(&bytes, &out), (at..at + 4).collect::<Vec<_>>());
    assert_eq!(out[at..at + 4], (-1i32).to_le_bytes());
    // A mesh renamed: its name's bytes.
    let mut doc = open("pc", &bytes, &store).unwrap();
    rename(&mut doc, "cloth_meshes", "asset_name", 0, "cape.3dc");
    let out = raw_file::write(&doc, &bytes).unwrap();
    let at = first + 28 * CAPE + 4 + 4;
    assert!(
        changed(&bytes, &out)
            .iter()
            .all(|&i| (at..at + 9).contains(&i))
    );
}

#[test]
fn a_cloak_profile_the_client_refuses_is_refused_in_its_words() {
    let store = store().unwrap();
    let bytes = profile(24);
    let name_at = 4 + 4;
    let cases: [(Vec<u8>, &str); 5] = [
        (bytes[..2].to_vec(), "Cloak profile is truncated"),
        (
            [&4097u32.to_le_bytes()[..], &bytes[4..]].concat(),
            "Cloak profile section count exceeds its authenticated entry",
        ),
        (
            {
                let mut b = bytes.clone();
                b[name_at] = 0;
                b
            },
            "Cloak profile mesh name is empty",
        ),
        (
            {
                let mut b = bytes.clone();
                b[name_at..name_at + 0x80].fill(b'a');
                b
            },
            "Cloak profile mesh name is not terminated",
        ),
        (
            {
                let mut b = bytes.clone();
                b[name_at + 1] = b':';
                b
            },
            "Cloak profile mesh name is not a safe archive-relative name",
        ),
    ];
    for (bad, words) in cases {
        let why = open("pc", &bad, &store).unwrap_err().to_string();
        assert!(why.contains(words), "{why}");
    }
    // The same names typed in the grid are refused at the save, in the same words.
    for (name, words) in [
        ("", "is empty"),
        ("a\\b.3dc", "not a safe"),
        (&*"m".repeat(128), "not terminated"),
    ] {
        let mut doc = open("pc", &bytes, &store).unwrap();
        rename(&mut doc, "base_meshes", "asset_name", 1, name);
        let why = raw_file::write(&doc, &bytes).unwrap_err().to_string();
        assert!(
            why.contains("base_meshes 1") && why.contains(words),
            "{why}"
        );
    }
    // Bytes after the third list are ignored by the client, and kept.
    let more = [bytes.clone(), vec![7; 10]].concat();
    let doc = open("pc", &more, &store).unwrap();
    assert_eq!(raw_file::write(&doc, &more).unwrap(), more);
}

/// A small, fixed generator: the same mutations every run.
struct Mutations(u64);

impl Mutations {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// `seed` with a few bytes changed, cut short, or longer.
    fn of(&mut self, seed: &[u8]) -> Vec<u8> {
        let mut b = seed.to_vec();
        match self.below(4) {
            0 => b.truncate(self.below(b.len() + 1)),
            1 => b.extend((0..self.below(600)).map(|_| self.next() as u8)),
            _ => {}
        }
        for _ in 0..1 + self.below(8) {
            if b.is_empty() {
                break;
            }
            let at = match self.below(3) {
                0 => self.below(b.len().min(16)),
                _ => self.below(b.len()),
            };
            b[at] = match self.below(4) {
                0 => 0,
                1 => 0xFF,
                _ => self.next() as u8,
            };
        }
        b
    }
}

#[test]
fn a_thousand_mutated_files_of_each_kind_never_panic_and_save_unchanged_when_they_open() {
    let store = store().unwrap();
    let seeds = [
        ("pc", profile(24)),
        ("ctl", ctl(28, &[1; 40])),
        ("dat", emblems(20, 20)),
    ];
    let mut m = Mutations(0x5DA7_A001_2727);
    for (extension, seed) in &seeds {
        let mut opened = 0;
        for _ in 0..1200 {
            let bytes = m.of(seed);
            let Ok(doc) = open(extension, &bytes, &store) else {
                continue;
            };
            opened += 1;
            assert_eq!(raw_file::write(&doc, &bytes).unwrap(), bytes, "{extension}");
            raw_file::form_of(doc.schema_id, &bytes).unwrap();
        }
        assert!(opened > 100, "{extension}: {opened}");
    }
}

/// `.dat` is generic, so a `.dat` is an emblem list only under `cloak\emblem\`; `.pc` and `.CTL` anywhere.
#[test]
fn a_dat_is_an_emblem_list_only_under_cloak_emblem() {
    let of = raw_file::schema_of_path;
    for path in [
        r"cloak\Emblem\EmblemList.dat",
        r"data\cloak\emblem\EmblemBack.DAT",
        "C:/x/Cloak/Emblem/f.dat",
    ] {
        assert_eq!(of(path), Some(*b"EMBL"), "{path}");
    }
    for path in [
        r"Interface\Setting.dat",
        r"Emblem\EmblemList.dat",
        r"cloak\EmblemList.dat",
        "EmblemList.dat",
    ] {
        assert_eq!(of(path), None, "{path}");
    }
    assert_eq!(
        raw_file::schema_of("dat"),
        None,
        "an extension alone is no emblem list"
    );
    assert_eq!(of(r"Cloth\cloak.pc"), Some(*b"CPRO"));
    assert_eq!(of(r"x\CLOTH_TEX.CTL"), Some(*b"CTEX"));
    assert_eq!(of(r"Monster\Monster.MON"), Some(*b"MON_"));
}
