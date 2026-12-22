//! Episode 8's BinarySData small tables as a source and a target:
//! `DBItemSellData` with its six `DBItemSellText_<language>` files for Cash.SData, `DBSetItemData` with its six
//! `DBSetItemText` files for SetItem.SData, and `DBDualLayerClothesData` (no texts) for DualLayerClothes.SData, each row
//! a record in the file's order (the specs of `ep8_tables.rs`).
//!
//! On the real Episode 8 sample: DBItemSellData 213 rows, its one column no legacy field reads is
//! Multi_BuyCost2; DBSetItemData 122 rows and DBDualLayerClothesData 76, every column read; each text file has every row,
//! none in the envelope. Episode 8's game reads DBItemSellData: goods_id as the product's number, type
//! as its tab and Multi_BuyCost1 as its price, as Cash.SData's +0x08, category and price.
//!
//! As a source, the rows are the legacy file the game's transcoder makes of them; listed: values too large for their
//! legacy field, columns the legacy file has no place for, texts without a row, earlier texts of a row listed twice, the
//! other five languages. As a target, the table is written over Episode 8's own files (the base, which the user
//! chooses): a row of the base keeps its other columns and its own text in each language it has one (a differing text
//! of the table is listed); a new row gets the table's text in all six, its price as the second one and 0 in the other columns; a row of the base the
//! table does not have is removed and listed. Each pair is read again and must be what was meant, else nothing is made.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::error::{FormatError, Result};
use crate::sdata::cash::CashFile;
use crate::sdata::ep8::{
    CODE, Db, Held, Key, Record, Spec, Text, texts_of, texts_twice, without_nul,
};
use crate::sdata::ep8_tables::{cash_file, clothes, products, set_file, set_record, sets};
use crate::sdata::episode::{Change, Lost};
use crate::sdata::episode_db::LANGUAGES;
use crate::sdata::fields::{cut, read_int, word_count};
use crate::sdata::item::sample;
use crate::sdata::set_item::SetItemFile;
use crate::sdata::{Kind, Output};

use super::CLOTHES_RECORD;

/// One of the three tables.
#[derive(Clone, Copy)]
pub(super) struct Table {
    kind: Kind,
    spec: fn() -> Spec,
    /// What a row is, for the lists.
    unit: &'static str,
}

pub(super) fn of(kind: Kind) -> Option<Table> {
    let (spec, unit): (fn() -> Spec, _) = match kind {
        Kind::Cash => (products, "product"),
        Kind::SetItem => (sets, "set"),
        Kind::DualLayerClothes => (clothes, "record"),
        _ => return None,
    };
    Some(Table { kind, spec, unit })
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

impl Table {
    fn data(&self) -> String {
        format!("{}.SData", (self.spec)().data)
    }

    fn text(&self) -> Option<&'static str> {
        Some((self.spec)().text).filter(|t| !t.is_empty())
    }

    fn legacy(&self) -> &'static str {
        self.kind.file_name()
    }

    /// The files a change into Episode 8's BinarySData is written over.
    pub fn base_names(&self) -> Vec<String> {
        let texts = self
            .text()
            .into_iter()
            .flat_map(|t| LANGUAGES.iter().map(move |l| format!("{t}_{l}.SData")));
        std::iter::once(self.data()).chain(texts).collect()
    }

    /// Whether `source` is this table of Episode 8's BinarySData.
    pub fn is_db(&self, source: &[(String, Vec<u8>)]) -> bool {
        let data = self.data();
        source
            .iter()
            .any(|(name, _)| bare(name).eq_ignore_ascii_case(&data))
    }

    /// The records of a plain legacy `body`, as Episode 8's rows stand for them, and the bytes after the last one.
    fn records(&self, body: &[u8]) -> Result<(Vec<Record>, usize)> {
        let records: Vec<Record> = match self.kind {
            Kind::Cash => CashFile::parse(body)?
                .products
                .iter()
                .map(|p| Record {
                    key: vec![i64::from(read_int(&p.head, 0, 4) as u32)],
                    fixed: p.head.to_vec(),
                    texts: p.texts.iter().map(|t| without_nul(t)).collect(),
                })
                .collect(),
            // A bonus of no bytes (no bonus) is "0" there, as Save to Episode 8's files writes it.
            Kind::SetItem => SetItemFile::parse(body)?
                .sets
                .iter()
                .map(set_record)
                .collect(),
            _ => {
                let length = super::read(self.kind, body)?;
                let rows = body[4..length].as_chunks::<CLOTHES_RECORD>().0;
                let record = |r: &[u8; CLOTHES_RECORD]| Record {
                    key: vec![read_int(r, 0, 2) as i64],
                    fixed: r.to_vec(),
                    texts: Vec::new(),
                };
                rows.iter().map(record).collect()
            }
        };
        Ok((records, body.len() - super::read(self.kind, body)?))
    }

    /// The plain legacy body of `records`, as the game's transcoder writes it.
    fn body(&self, records: &[Record]) -> Result<Vec<u8>> {
        match self.kind {
            Kind::Cash => cash_file(records)?.write(),
            Kind::SetItem => set_file(records).write(),
            _ => {
                let mut body = word_count(records.len())?.to_vec();
                body.extend(records.iter().flat_map(|r| &r.fixed));
                Ok(body)
            }
        }
    }

    /// `source`, the data file with its one text file, as the legacy file's plain body, with what it has no place for
    /// and what it takes from elsewhere.
    pub fn legacy_body(
        &self,
        source: &[(String, Vec<u8>)],
    ) -> Result<(Vec<u8>, Vec<Lost>, Vec<String>)> {
        let files = held(source);
        let spec = (self.spec)();
        let db = Db::open((self.spec)(), &files)?;
        let records = db.records()?;
        let body = self.body(&records)?;
        let (again, _) = self.records(&body)?;
        let read = |r: &Record| (r.fixed.clone(), r.texts.clone());
        if !again.iter().map(read).eq(records.iter().map(read)) {
            return Err(FormatError::invalid(format!(
                "{} does not read again as the rows made of it, so nothing was made",
                self.data()
            )));
        }

        let mut lost = Vec::new();
        let mut add = |what: String, rows: Vec<String>| {
            if !rows.is_empty() {
                lost.push(Lost {
                    unit: self.unit,
                    ..Lost::of(what, rows)
                });
            }
        };
        for (name, width, keys) in db.cut_cells() {
            let what = format!(
                "{name} (too large for its {width} byte{} in {})",
                plural(width),
                self.legacy()
            );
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
                "{} column{} {} has no place for ({})",
                names.len(),
                plural(names.len()),
                self.legacy(),
                names.join(", ")
            );
            add(what, rows.iter().map(i64::to_string).collect());
        }
        let mut filled = Vec::new();
        let Some(name) = self.text() else {
            return Ok((body, lost, filled));
        };
        let Some(text) = files.iter().find(|f| f.name().starts_with(name)) else {
            filled.push(format!(
                "names and texts are empty: the source has no {name} file"
            ));
            return Ok((body, lost, filled));
        };
        let keys: HashSet<&Key> = records.iter().map(|r| &r.key).collect();
        let alone = texts_of(text, &spec)?.into_iter().map(|(key, _)| key);
        let alone: Vec<String> = alone
            .filter(|key| !keys.contains(key))
            .map(|k| id(&k))
            .collect();
        add(
            format!("texts in {} without a row in {}", text.name(), self.data()),
            alone,
        );
        let twice = texts_twice(text, &spec)?;
        add(
            format!(
                "earlier texts of a {} listed twice in {} (the last one is kept)",
                self.unit,
                text.name()
            ),
            twice.iter().map(|k| id(k)).collect(),
        );
        // The table holds the one language it was opened with; the other five files are not read.
        let upper = text.name().to_ascii_uppercase();
        let others: Vec<String> = (LANGUAGES.iter())
            .filter(|l| !upper.contains(&format!("_{l}")))
            .map(|l| format!("{name}_{l}.SData"))
            .collect();
        let what = format!(
            "texts in {} ({} holds one language: {}'s)",
            others.join(", "),
            self.legacy(),
            text.name()
        );
        lost.push(Lost {
            unit: self.unit,
            ..Lost::of(what, Vec::new())
        });
        Ok((body, lost, filled))
    }

    /// The plain legacy `body` written over `base`, Episode 8's data file and its six text files when it has texts.
    pub fn write_over(self, body: &[u8], base: &[(String, Vec<u8>)]) -> Result<Change> {
        let base = held(base);
        let spec = (self.spec)();
        let find =
            |name: &str| {
                base.iter().find(|f| f.name().eq_ignore_ascii_case(name)).ok_or_else(|| {
                FormatError::invalid(format!(
                    "Episode 8's files to write over have no {name}: choose the folder with {}",
                    self.base_names().join(", ")
                ))
            })
            };
        let data = find(&self.data())?;
        let texts: Vec<&Held> = match self.text() {
            Some(t) => LANGUAGES
                .iter()
                .map(|l| find(&format!("{t}_{l}.SData")))
                .collect::<Result<_>>()?,
            None => Vec::new(),
        };
        let theirs: Vec<HashMap<Key, Vec<Text>>> = texts
            .iter()
            .map(|t| Ok(texts_of(t, &spec)?.into_iter().collect()))
            .collect::<Result<_>>()?;
        let db = Db::open((self.spec)(), std::slice::from_ref(data))?;
        let was: HashMap<Key, Record> = db
            .records()?
            .into_iter()
            .map(|r| (r.key.clone(), r))
            .collect();
        let (mut made, rest) = self.records(body)?;
        let mut lost = self.unheld(&mut made, &db);
        lost.extend(self.listed(&made, rest, &was, &theirs, &spec));
        // The client reads the count's low word.
        let high = u16::from_le_bytes([body[2], body[3]]);
        if high != 0 {
            let what = format!(
                "the record count's high word ({high}), which the game does not read (Episode 8's files have no place \
                 for it)"
            );
            lost.push(Lost::of(what, Vec::new()));
        }
        let mut filled = self.filled(&made, &was, &theirs, &db);
        let code = spec.texts.iter().position(|t| t == CODE);

        let mut outputs: Vec<Output> = Vec::new();
        let mut counts = Vec::new();
        for l in 0..texts.len().max(1) {
            let records: Vec<Record> = made
                .iter()
                .map(|m| Record {
                    texts: self.texts_in(m, l, code, &was, &theirs),
                    ..m.clone()
                })
                .collect();
            let pair: Vec<Held> = std::iter::once(data)
                .chain(texts.get(l).copied())
                .cloned()
                .collect();
            self.one_text_each(&records, &spec)?;
            let mut notes = Vec::new();
            let written = Db::open((self.spec)(), &pair)?.write(&records, &mut notes)?;
            let again: Vec<Held> = written
                .iter()
                .map(|o| Held::read(o.name.clone(), &o.bytes))
                .collect();
            if written.len() != pair.len() || Db::open((self.spec)(), &again)?.records()? != records
            {
                return Err(FormatError::invalid(format!(
                    "{} does not read again as written, so nothing was made",
                    written
                        .iter()
                        .map(|o| bare(&o.name))
                        .collect::<Vec<_>>()
                        .join(" and ")
                )));
            }
            let mut written = written.into_iter();
            let data_out = written
                .next()
                .ok_or_else(|| FormatError::invalid("Episode 8's files were not all written"))?;
            if let Some(text) = again.get(1) {
                counts.push(texts_of(text, &spec)?.len());
            }
            if l == 0 {
                filled.extend(notes);
                outputs.push(data_out);
            } else if data_out.bytes != outputs[0].bytes {
                return Err(FormatError::invalid(format!(
                    "{} came out other by language, so nothing was made",
                    self.data()
                )));
            }
            outputs.extend(written);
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

    /// The texts a row gets in language `l`: the base row's own where it has a text row there, none where it has one in
    /// another language only (Episode 8's own gaps), else the table's; the product code is always the table's.
    fn texts_in(
        &self,
        m: &Record,
        l: usize,
        code: Option<usize>,
        was: &HashMap<Key, Record>,
        theirs: &[HashMap<Key, Vec<Text>>],
    ) -> Vec<Text> {
        let own = theirs.get(l).and_then(|t| t.get(&m.key));
        let gapped = gapped(&m.key, was, theirs);
        let mut others = 0;
        let mut text = |(t, mine): (usize, &Text)| {
            if Some(t) == code {
                return mine.clone();
            }
            let at = others;
            others += 1;
            match own {
                Some(own) => own[at].clone(),
                None if gapped => Vec::new(),
                None => mine.clone(),
            }
        };
        m.texts.iter().enumerate().map(&mut text).collect()
    }

    /// Refuses ids that rows of different texts share, naming each with how many rows hold it: Episode 8 keeps one text
    /// for each, as `ep8.rs` `one_text_each` refuses at its first such id.
    fn one_text_each(&self, records: &[Record], spec: &Spec) -> Result<()> {
        let mut by_id: BTreeMap<&Key, Vec<&Record>> = BTreeMap::new();
        records
            .iter()
            .for_each(|r| by_id.entry(&r.key).or_default().push(r));
        let differ = |a: &Record, b: &Record| {
            let mut texts = spec.texts.iter().zip(a.texts.iter().zip(&b.texts));
            texts.any(|(name, (a, b))| name != CODE && a != b)
        };
        let shared: Vec<String> = by_id
            .iter()
            .filter(|(_, rows)| rows.iter().any(|r| differ(rows[0], r)))
            .map(|(key, rows)| format!("{}: {} {}s", id(key), rows.len(), self.unit))
            .collect();
        if shared.is_empty() {
            return Ok(());
        }
        let key = if self.kind == Kind::Cash {
            "unknown08"
        } else {
            "id"
        };
        let (n, unit) = (shared.len(), self.unit);
        Err(FormatError::invalid(format!(
            "{n} {key} value{} {} held by {unit}s with different texts, and Episode 8 keeps one text for each: give each of \
             those {unit}s its own {key} ({})",
            plural(n),
            if n == 1 { "is" } else { "are" },
            sample(&shared)
        )))
    }

    /// Per field, the rows with a value no column of the base holds; those fields become 0 in `made`.
    fn unheld(&self, made: &mut [Record], db: &Db<'_>) -> Vec<Lost> {
        let mut lost = Vec::new();
        for (name, at, width) in db.missing() {
            let rows: Vec<String> = made
                .iter()
                .filter(|m| read_int(&m.fixed, at, width) != 0)
                .map(|m| id(&m.key))
                .collect();
            if !rows.is_empty() {
                let what = format!("{name} (Episode 8's {} has no column for it)", self.data());
                lost.push(Lost {
                    unit: self.unit,
                    ..Lost::of(what, rows)
                });
            }
            made.iter_mut()
                .for_each(|m| m.fixed[at..at + width].fill(0));
        }
        lost
    }

    /// What the files cannot keep of the table besides its fields: texts no language keeps, the bytes after the last
    /// record, the base's rows the table does not have.
    fn listed(
        &self,
        made: &[Record],
        rest: usize,
        was: &HashMap<Key, Record>,
        theirs: &[HashMap<Key, Vec<Text>>],
        spec: &Spec,
    ) -> Vec<Lost> {
        let mut lost = Vec::new();
        let mut add = |what: String, rows: Vec<String>| {
            if !rows.is_empty() {
                lost.push(Lost {
                    unit: self.unit,
                    ..Lost::of(what, rows)
                });
            }
        };
        let others = spec
            .texts
            .iter()
            .enumerate()
            .filter(|(_, name)| *name != CODE);
        for (at, (t, name)) in others.enumerate() {
            let other = |m: &&Record| {
                let own: Vec<&[u8]> = theirs
                    .iter()
                    .filter_map(|o| o.get(&m.key))
                    .map(|o| cut(&o[at]))
                    .collect();
                // Written nowhere: each language has its own row, or keeps its gap. Read as a client reads a text.
                let nowhere = gapped(&m.key, was, theirs) || own.len() == theirs.len();
                let mine = cut(&m.texts[t]);
                !mine.is_empty() && !own.is_empty() && nowhere && !own.contains(&mine)
            };
            let rows: Vec<String> = made.iter().filter(other).map(|m| id(&m.key)).collect();
            let key = if self.kind == Kind::Cash {
                "unknown08"
            } else {
                "id"
            };
            add(
                format!(
                    "{name} (not kept: Episode 8's row of the same {key} keeps its own in each language it has one, \
                     even where the {}'s numbers differ)",
                    self.unit
                ),
                rows,
            );
        }
        let now: HashSet<&Key> = made.iter().map(|m| &m.key).collect();
        let removed: BTreeSet<i64> = was
            .keys()
            .filter(|k| !now.contains(k))
            .map(|k| k[0])
            .collect();
        add(
            format!(
                "{}s of Episode 8's files the table does not have (removed from them)",
                self.unit
            ),
            removed.iter().map(i64::to_string).collect(),
        );
        if rest > 0 {
            let what = format!(
                "{rest} bytes after the last {} (Episode 8's files have no place for them)",
                self.unit
            );
            lost.push(Lost {
                unit: self.unit,
                ..Lost::of(what, Vec::new())
            });
        }
        lost
    }

    /// What the files take from elsewhere than the table: the columns no legacy field holds, the texts of rows without a
    /// text row of their own.
    fn filled(
        &self,
        made: &[Record],
        was: &HashMap<Key, Record>,
        theirs: &[HashMap<Key, Vec<Text>>],
        db: &Db<'_>,
    ) -> Vec<String> {
        let mut filled = Vec::new();
        let ids = |keep: &dyn Fn(&Record) -> bool| -> Vec<String> {
            made.iter()
                .filter(|m| keep(m))
                .map(|m| id(&m.key))
                .collect()
        };
        let unread = db.unread_columns();
        let kept = ids(&|m| was.contains_key(&m.key));
        if !unread.is_empty() && !kept.is_empty() {
            filled.push(format!(
                "{} of {} {}{} ({}): Episode 8's row of the same id keeps its own; {} has no place for {}",
                unread.join(", "),
                kept.len(),
                self.unit,
                plural(kept.len()),
                sample(&kept),
                self.legacy(),
                if unread.len() == 1 { "it" } else { "them" }
            ));
        }
        let given = ids(&|m| {
            !gapped(&m.key, was, theirs) && theirs.iter().any(|t| !t.contains_key(&m.key))
        });
        if !given.is_empty() {
            filled.push(format!(
                "texts of {} {}{} with no text row yet in some or all six languages ({}): the table's own there",
                given.len(),
                self.unit,
                plural(given.len()),
                sample(&given)
            ));
        }
        filled
    }
}

/// Whether `key` is a row of the base with a text in some language: it keeps its own texts, and none where it has none
/// (Episode 8's own gaps, so an unchanged table writes the files back byte for byte).
fn gapped(key: &Key, was: &HashMap<Key, Record>, theirs: &[HashMap<Key, Vec<Text>>]) -> bool {
    was.contains_key(key) && theirs.iter().any(|t| t.contains_key(key))
}
