//! Episode 8's BinarySData monsters, `DBMonsterData` with its six `DBMonsterText_<language>` files, as a source and a
//! target of a change of format, in the steps of the items
//! (`episode_db.rs`). On the real Episode 8 sample: DBMonsterData has the 19 columns the game's
//! transcoder puts in the 31 bytes, the four colour columns the client reads by name,
//! and 70 no legacy file holds (exp, money, drops, stats, states, skills,
//! the attacks' numbers); 5,098 rows, each language's text file 5,098.
//!
//! As a source, the data file and its one text file are the Monster.SData the game's transcoder makes of them
//! (record n is monster n, the last row of an id counts, a cell the set lacks is 0,
//! an id with no row is a name of one NUL and 31 zero bytes), with the colour after the 31 when the file has colour
//! columns (one it lacks: the value the client draws without it). Listed: rows outside ids 0-65534, the earlier rows of
//! an id, cells too large for their bytes, the 70 columns (one line), texts without a monster, earlier names of an id its
//! text file lists twice, the other languages.
//!
//! As a target, the table is written over Episode 8's own seven files (the base, which the user chooses). A monster the
//! base has keeps its row's other columns and its own name in each language it has one; a name none of its six has is
//! listed. A new monster gets its one name in all six and 0 in the other columns (Filled in). A 31-byte table keeps each
//! row's colour, and a new monster gets 1, 0, 50, 0. An empty monster the base has no row for gets none, as the game
//! makes it. A monster of the base the table does not have is removed, and listed. The six pairs are read again and
//! must be what was meant, else nothing is made.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

use crate::error::{FormatError, Result};
use crate::sdata::Output;
use crate::sdata::ep8::{
    Db, Held, Key, Record, Spec, Text, texts_of, texts_twice, with_nul, without_nul,
};
use crate::sdata::ep8_tables::{monster_file, monsters};
use crate::sdata::episode::{Change, Lost};
use crate::sdata::episode_db::LANGUAGES;
use crate::sdata::fields::{Slot, read_int, write_int};
use crate::sdata::item::sample;
use crate::sdata::monster::{COLOUR, COLOUR_SLOTS, MonsterFile, MonsterRecord, NEW_COLOUR, TAIL};

const DATA: &str = "DBMonsterData.SData";
const TEXT: &str = "DBMonsterText";
/// Where the colour is: after the 31 bytes.
const COLOURS: Range<usize> = TAIL..TAIL + COLOUR;

/// DBMonsterData's columns as a monster's 36 bytes: the transcoder's 31, then the colour. Every one of them is the
/// legacy table's, so none is left to 0 in a new row.
fn spec() -> Spec {
    let mut spec = monsters();
    spec.unkept = &[];
    spec.fields
        .extend(COLOUR_SLOTS.iter().filter_map(|&(name, slot)| match slot {
            Slot::Int { at, width } => Some((name.to_owned(), TAIL + at, width)),
            Slot::List { .. } => None,
        }));
    spec
}

fn bare(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn held(named: &[(String, Vec<u8>)]) -> Vec<Held> {
    let file = |(name, bytes): &(String, Vec<u8>)| Held::read(bare(name).to_owned(), bytes);
    named.iter().map(file).collect()
}

fn id(key: &[i64]) -> String {
    key.first().map(i64::to_string).unwrap_or_default()
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// The seven files a change into Episode 8's BinarySData is written over.
pub(super) fn base_names() -> Vec<String> {
    let texts = LANGUAGES.iter().map(|l| format!("{TEXT}_{l}.SData"));
    std::iter::once(DATA.to_owned()).chain(texts).collect()
}

/// Whether `source` is Episode 8's BinarySData monster table.
pub(super) fn is_db(source: &[(String, Vec<u8>)]) -> bool {
    source
        .iter()
        .any(|(name, _)| bare(name).eq_ignore_ascii_case(DATA))
}

/// `fixed`, a row's 36 bytes as read, with each colour field the file has no column for (`missing`) the value the client
/// draws without it (`value_or`), as Monster.SData's colour reads it.
fn drawn(fixed: &[u8], missing: &[(&str, usize, usize)]) -> Vec<u8> {
    let mut fixed = fixed.to_vec();
    for &(_, at, width) in missing.iter().filter(|m| COLOURS.contains(&m.1)) {
        write_int(
            &mut fixed,
            at,
            width,
            read_int(&NEW_COLOUR, at - TAIL, width),
        );
    }
    fixed
}

/// `source`, DBMonsterData with its text file, as Monster.SData, with what Monster.SData has no place for.
pub(super) fn from_db(source: &[(String, Vec<u8>)]) -> Result<(MonsterFile, Vec<Lost>)> {
    let files = held(source);
    let db = Db::open(spec(), &files)?;
    let all = db.records()?;
    let records = db.held()?;
    let mut last: HashMap<&Key, usize> = HashMap::new();
    for (i, r) in records.iter().enumerate() {
        last.insert(&r.key, i);
    }
    let lasts: Vec<&Record> = (records.iter().enumerate())
        .filter(|(i, r)| last[&r.key] == *i)
        .map(|(_, r)| r)
        .collect();
    let missing = db.missing();
    let mut file = monster_file(&records)?;
    // The game's record of an id with no row: a name of one NUL.
    let ids: HashSet<i64> = records.iter().map(|r| r.key[0]).collect();
    let gaps = (file.monsters.iter_mut().enumerate()).filter(|(i, _)| !ids.contains(&(*i as i64)));
    gaps.for_each(|(_, m)| m.name = vec![0]);
    if COLOUR_SLOTS.len() > missing.iter().filter(|m| COLOURS.contains(&m.1)).count() {
        file.colours = vec![NEW_COLOUR; file.monsters.len()];
        for r in &lasts {
            let fixed = drawn(&r.fixed, &missing);
            file.colours[r.key[0] as usize].copy_from_slice(&fixed[COLOURS]);
        }
    }
    read_again(&file, &lasts, &missing)?;

    let mut lost = Vec::new();
    let mut add = |what: String, rows: Vec<String>| {
        if !rows.is_empty() {
            lost.push(Lost::monsters(what, rows));
        }
    };
    let kept: HashSet<&Key> = last.keys().copied().collect();
    let outside = all.iter().filter(|r| !kept.contains(&r.key));
    add(
        "rows outside ids 0-65534 (Monster.SData has no place for them)".into(),
        outside.map(|r| id(&r.key)).collect(),
    );
    let twice = (records.iter().enumerate()).filter(|(i, r)| last[&r.key] != *i);
    add(
        "earlier rows of a monster listed twice (the last one is kept)".into(),
        twice.map(|(_, r)| id(&r.key)).collect(),
    );
    for (name, width, keys) in db.cut_cells() {
        // An attack type is a skill id whose low byte the legacy file holds.
        let what = match name.starts_with("attacktype") {
            true => format!(
                "{name} (a skill id; Monster.SData keeps its low byte, as the game's own file does)"
            ),
            false => format!(
                "{name} (too large for its {width} byte{} in Monster.SData)",
                plural(width)
            ),
        };
        add(what, keys.iter().map(|k| id(k)).collect());
    }
    let unread = db.unread();
    if !unread.is_empty() {
        let names: Vec<&str> = unread.iter().map(|(name, _)| name.as_str()).collect();
        let rows: BTreeSet<i64> = unread
            .iter()
            .flat_map(|(_, keys)| keys.iter().map(|k| k[0]))
            .collect();
        let what = format!(
            "{} column{} Monster.SData has no place for ({})",
            names.len(),
            plural(names.len()),
            names.join(", ")
        );
        add(what, rows.iter().map(i64::to_string).collect());
    }
    if let Some(text) = files.iter().find(|f| f.name().starts_with(TEXT)) {
        let keys: HashSet<&Key> = all.iter().map(|r| &r.key).collect();
        let alone = texts_of(text, &spec())?.into_iter().map(|(key, _)| key);
        let alone: Vec<String> = alone
            .filter(|key| !keys.contains(key))
            .map(|k| id(&k))
            .collect();
        add(
            format!(
                "texts in {} without a monster in DBMonsterData",
                text.name()
            ),
            alone,
        );
        // Of a key listed twice the table holds the last row.
        let twice = texts_twice(text, &spec())?;
        add(
            format!(
                "earlier names of a monster listed twice in {} (the last one is kept)",
                text.name()
            ),
            twice.iter().map(|k| id(k)).collect(),
        );
        // The table holds the one language it was opened with; the other five files are not read.
        let upper = text.name().to_ascii_uppercase();
        let others: Vec<String> = (LANGUAGES.iter())
            .filter(|l| !upper.contains(&format!("_{l}")))
            .map(|l| format!("{TEXT}_{l}.SData"))
            .collect();
        let what = format!(
            "names in {} (Monster.SData holds one language: {}'s)",
            others.join(", "),
            text.name()
        );
        lost.push(Lost::of(what, Vec::new()));
    }
    Ok((file, lost))
}

/// Refuses `file` unless it reads again as the rows `lasts`, record for record, and holds no other monster.
fn read_again(
    file: &MonsterFile,
    lasts: &[&Record],
    missing: &[(&str, usize, usize)],
) -> Result<()> {
    let again = MonsterFile::parse(&file.write())?;
    let same = |r: &&Record| {
        let at = r.key[0] as usize;
        let colour = again.colours.get(at).map(|c| &c[..]);
        again.monsters.get(at).is_some_and(|m| {
            m.tail[..] == r.fixed[..TAIL]
                && m.name == with_nul(&r.texts[0])
                && colour.is_none_or(|c| *c == drawn(&r.fixed, missing)[COLOURS])
        })
    };
    let rows: HashSet<usize> = lasts.iter().map(|r| r.key[0] as usize).collect();
    let empty = |(i, m): (usize, &MonsterRecord)| {
        rows.contains(&i) || (m.tail == [0; TAIL] && m.name == [0])
    };
    if again != *file || !lasts.iter().all(same) || !again.monsters.iter().enumerate().all(empty) {
        return Err(FormatError::invalid(
            "DBMonsterData does not read again as the monsters made of it, so nothing was made",
        ));
    }
    Ok(())
}

/// A monster of the table as a row of Episode 8's files: its key, its 36 bytes as written (a field the files have no
/// column for is 0 there), its name.
struct Row {
    key: Key,
    fixed: Vec<u8>,
    name: Text,
}

/// The rows the monsters of `file` become. An empty monster (31 zero bytes, a name of NULs) the base has no row for
/// gets none; a 31-byte table's monster takes its row's colour, else 1, 0, 50, 0.
fn rows(
    file: &MonsterFile,
    was: &HashMap<Key, Record>,
    missing: &[(&str, usize, usize)],
) -> Vec<Row> {
    let row = |(i, m): (usize, &MonsterRecord)| {
        let key: Key = vec![i as i64];
        let empty = m.tail == [0; TAIL] && m.name.iter().all(|&b| b == 0);
        if empty && !was.contains_key(&key) {
            return None;
        }
        let theirs = |r: &Record| drawn(&r.fixed, missing)[COLOURS].to_vec();
        let colour = match file.colours.get(i) {
            Some(c) => c.to_vec(),
            None => was.get(&key).map_or(NEW_COLOUR.to_vec(), theirs),
        };
        let mut fixed = [&m.tail[..], &colour[..]].concat();
        for &(_, at, width) in missing {
            fixed[at..at + width].fill(0);
        }
        Some(Row {
            key,
            fixed,
            name: without_nul(&m.name),
        })
    };
    file.monsters.iter().enumerate().filter_map(row).collect()
}

/// Whether `key` is a row of the base with a name in some language: it keeps its own names, and none where it has none
/// (Episode 8's own gaps, so an unchanged table writes the files back byte for byte). Any other monster gets the table's
/// name in each language without a row of its own.
fn gapped(key: &Key, was: &HashMap<Key, Record>, theirs: &[HashMap<Key, Vec<Text>>]) -> bool {
    was.contains_key(key) && theirs.iter().any(|t| t.contains_key(key))
}

/// Per field of the 36 bytes, the monsters whose value reads otherwise from the files: a field with no column, the colour
/// of an empty monster that gets no row. A 31-byte table's colour is not its own, so not compared.
fn unheld(file: &MonsterFile, made: &[Row], missing: &[(&str, usize, usize)]) -> Vec<Lost> {
    let by_id: HashMap<usize, &Row> = made.iter().map(|r| (r.key[0] as usize, r)).collect();
    let width = if file.colours.is_empty() {
        TAIL
    } else {
        TAIL + COLOUR
    };
    let fields = spec().fields;
    let mut rows: Vec<Vec<String>> = vec![Vec::new(); fields.len()];
    for (i, m) in file.monsters.iter().enumerate() {
        let colour = file.colours.get(i).map_or(&[][..], |c| &c[..]);
        let source = [&m.tail[..], colour].concat();
        let read = match by_id.get(&i) {
            Some(row) => drawn(&row.fixed, missing),
            None => [&[0; TAIL][..], &NEW_COLOUR[..]].concat(),
        };
        for (f, (_, at, w)) in fields.iter().enumerate() {
            if at + w <= width && read_int(&source, *at, *w) != read_int(&read, *at, *w) {
                rows[f].push(i.to_string());
            }
        }
    }
    let lines = fields.iter().zip(rows).filter(|(_, rows)| !rows.is_empty());
    let what = |name: &str| format!("{name} (Episode 8's files have no place for it)");
    lines
        .map(|((name, ..), rows)| Lost::monsters(what(name), rows))
        .collect()
}

/// What the files cannot keep of the table besides its fields: names no language keeps, the bytes after the last
/// monster, the base's monsters the table does not have.
fn listed(
    made: &[Row],
    rest: &[u8],
    was: &HashMap<Key, Record>,
    theirs: &[HashMap<Key, Vec<Text>>],
) -> Vec<Lost> {
    let mut lost = Vec::new();
    let other = |m: &&Row| {
        let own: Vec<&Text> = theirs
            .iter()
            .filter_map(|t| t.get(&m.key))
            .map(|t| &t[0])
            .collect();
        // Written nowhere: each language has its own row, or keeps its gap.
        let nowhere = gapped(&m.key, was, theirs) || own.len() == theirs.len();
        !m.name.is_empty() && !own.is_empty() && nowhere && !own.contains(&&m.name)
    };
    let rows: Vec<String> = made.iter().filter(other).map(|m| id(&m.key)).collect();
    if !rows.is_empty() {
        let what = "name (not kept: the EP8 row keeps its own name in each language it has one)";
        lost.push(Lost::monsters(what, rows));
    }
    if !rest.is_empty() {
        let what = format!(
            "{} bytes after the last monster (Episode 8's files have no place for them)",
            rest.len()
        );
        lost.push(Lost::of(what, Vec::new()));
    }
    let now: HashSet<&Key> = made.iter().map(|m| &m.key).collect();
    let removed: BTreeSet<i64> = was
        .keys()
        .filter(|k| !now.contains(k))
        .map(|k| k[0])
        .collect();
    if !removed.is_empty() {
        let what = "monsters of Episode 8's files the table does not have (removed from them)";
        lost.push(Lost::monsters(
            what,
            removed.iter().map(i64::to_string).collect(),
        ));
    }
    lost
}

/// What the files take from elsewhere than the table: the colour of a 31-byte table's monsters, the names of monsters
/// without a text row of their own.
fn filled(
    file: &MonsterFile,
    made: &[Row],
    was: &HashMap<Key, Record>,
    theirs: &[HashMap<Key, Vec<Text>>],
) -> Vec<String> {
    let mut filled = Vec::new();
    let ids = |keep: &dyn Fn(&Row) -> bool| -> Vec<String> {
        made.iter()
            .filter(|m| keep(m))
            .map(|m| id(&m.key))
            .collect()
    };
    if file.colours.is_empty() {
        let new = ids(&|m| !was.contains_key(&m.key));
        if !new.is_empty() {
            filled.push(format!(
                "colour 1, 0, 50, 0 for {} new monster{} ({}): what the game draws a monster without a colour with; a \
                 31-byte record has none",
                new.len(),
                plural(new.len()),
                sample(&new)
            ));
        }
        let kept = ids(&|m| was.contains_key(&m.key));
        if !kept.is_empty() {
            filled.push(format!(
                "colour of {} monster{} ({}): their row's own in Episode 8's files; a 31-byte record has none",
                kept.len(),
                plural(kept.len()),
                sample(&kept)
            ));
        }
    }
    // A row of the files keeps its other columns by id, the table's monster there or another one.
    let other = ids(&|m| {
        was.get(&m.key)
            .is_some_and(|r| r.fixed[..4] != m.fixed[..4])
    });
    if !other.is_empty() {
        filled.push(format!(
            "exp, money, drops, stats, states and skills of {} monster{} ({}): Episode 8's row of the same id keeps \
             its own, where the table's model or level is another one",
            other.len(),
            plural(other.len()),
            sample(&other)
        ));
    }
    let given =
        ids(&|m| !gapped(&m.key, was, theirs) && theirs.iter().any(|t| !t.contains_key(&m.key)));
    if !given.is_empty() {
        filled.push(format!(
            "names of {} monster{} with no text row yet in some or all six languages ({}): the table's own there",
            given.len(),
            plural(given.len()),
            sample(&given)
        ));
    }
    filled
}

/// `file` (`rest` after its last monster) written over `base`, Episode 8's DBMonsterData and its six text files.
pub(super) fn to_db(file: &MonsterFile, rest: &[u8], base: &[(String, Vec<u8>)]) -> Result<Change> {
    let base = held(base);
    let find = |name: &str| {
        base.iter()
            .find(|f| f.name().eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                FormatError::invalid(format!(
                    "Episode 8's files to write over have no {name}: choose the folder with {DATA} and its six text files"
                ))
            })
    };
    let data = find(DATA)?;
    let texts: Vec<&Held> = LANGUAGES
        .iter()
        .map(|l| find(&format!("{TEXT}_{l}.SData")))
        .collect::<Result<_>>()?;
    let theirs: Vec<HashMap<Key, Vec<Text>>> = texts
        .iter()
        .map(|t| Ok(texts_of(t, &spec())?.into_iter().collect()))
        .collect::<Result<_>>()?;
    let db = Db::open(spec(), std::slice::from_ref(data))?;
    let missing = db.missing();
    let was: HashMap<Key, Record> = db.held()?.into_iter().map(|r| (r.key.clone(), r)).collect();
    let made = rows(file, &was, &missing);
    let mut lost = unheld(file, &made, &missing);
    lost.extend(listed(&made, rest, &was, &theirs));
    let mut filled = filled(file, &made, &was, &theirs);

    let mut outputs: Vec<Output> = Vec::new();
    let mut counts = Vec::new();
    for (l, text) in texts.iter().enumerate() {
        let names = |m: &Row| match theirs[l].get(&m.key) {
            Some(own) => own.clone(),
            None if gapped(&m.key, &was, &theirs) => vec![Vec::new()],
            None => vec![m.name.clone()],
        };
        let records: Vec<Record> = made
            .iter()
            .map(|m| Record {
                key: m.key.clone(),
                fixed: m.fixed.clone(),
                texts: names(m),
            })
            .collect();
        let pair = [data.clone(), (*text).clone()];
        let mut notes = Vec::new();
        let written = Db::open(spec(), &pair)?.write(&records, &mut notes)?;
        let [data_out, text_out]: [Output; 2] = written
            .try_into()
            .map_err(|_| FormatError::invalid("Episode 8's files were not all written"))?;
        let again = [
            Held::read(data_out.name.clone(), &data_out.bytes),
            Held::read(text_out.name.clone(), &text_out.bytes),
        ];
        let read = Db::open(spec(), &again)?.held()?;
        let read: HashMap<&Key, &Record> = read.iter().map(|r| (&r.key, r)).collect();
        let as_meant = |r: &Record| read.get(&r.key).is_some_and(|got| *got == r);
        if read.len() != records.len() || !records.iter().all(as_meant) {
            return Err(FormatError::invalid(format!(
                "{DATA} and {} do not read again as written, so nothing was made",
                text_out.name
            )));
        }
        counts.push(texts_of(&again[1], &spec())?.len());
        if l == 0 {
            filled.extend(notes);
            outputs.push(data_out);
        } else if data_out.bytes != outputs[0].bytes {
            return Err(FormatError::invalid(format!(
                "{DATA} came out other by language, so nothing was made"
            )));
        }
        outputs.push(text_out);
    }
    let before: Vec<usize> = theirs.iter().map(HashMap::len).collect();
    let one = |c: &[usize]| c.windows(2).all(|w| w[0] == w[1]);
    if one(&before) && !one(&counts) {
        return Err(FormatError::invalid(
            "the six text files would not keep one row count, so nothing was made",
        ));
    }
    if !one(&before) {
        filled.push(format!(
            "the six text files had different row counts already ({before:?}); now {counts:?}"
        ));
    }
    Ok(Change {
        outputs,
        lost,
        filled,
        same: false,
        fields: Vec::new(),
    })
}
