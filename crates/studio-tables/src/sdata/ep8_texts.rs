//! An Episode 8 language file (`DBItemText_GER.SData`) for the rows of an open table with the same keys. A text is read as
//! opening the file with its table reads it ([`super::ep8_file`]).

use std::collections::HashMap;

use super::ep8::{CODE, Held, Key, Spec, Text, texts_of, with_nul};
use super::ep8_file::Ep8Format;
use super::fields::{cut, int_of, tables_of};
use super::{CASH, ITEM, MONS, SETI, SKIL, cash, ep8_tables, monster, set_item, skill};
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::tables::text::CodePage;
use crate::tables::{Path, Step};

/// What a table keeps of a stored text.
type Read = fn(&[u8]) -> &[u8];

/// A list with its language files.
struct Place {
    /// How their names start.
    files: &'static str,
    spec: fn() -> Spec,
    table: [u8; 4],
    list: &'static str,
    /// The rows, in a message.
    what: &'static str,
    /// What they are found by, for the user.
    key: &'static str,
    /// The fields each text goes to, in the spec's order. A set's other texts are its bonuses.
    to: &'static [(&'static [&'static str], Read)],
}

const SKILL_TEXTS: &[(&[&str], Read)] = &[
    (&["name"], skill::read_text),
    (&["description"], skill::read_text),
];

const PLACES: &[Place] = &[
    Place {
        files: "DBItemText",
        spec: ep8_tables::items,
        table: ITEM,
        list: "items",
        what: "items",
        key: "key",
        to: &[(&["name", "name_text"], cut), (&["description"], cut)],
    },
    Place {
        files: "DBMonsterText",
        spec: ep8_tables::monsters,
        table: MONS,
        list: "monsters",
        what: "monsters",
        key: "#",
        to: &[(&["display_name"], cut)],
    },
    Place {
        files: "DBSkillText",
        spec: || ep8_tables::skills(false),
        table: SKIL,
        list: "skills",
        what: "skills",
        key: "id and level",
        to: SKILL_TEXTS,
    },
    Place {
        files: "DBNpcSkillText",
        spec: || ep8_tables::skills(true),
        table: SKIL,
        list: "npc_skills",
        what: "NPC skills",
        key: "id and level",
        to: SKILL_TEXTS,
    },
    Place {
        files: "DBSetItemText",
        spec: ep8_tables::sets,
        table: SETI,
        list: "sets",
        what: "item sets",
        key: "id",
        to: &[(&["name"], cut)],
    },
    Place {
        files: "DBItemSellText",
        spec: ep8_tables::products,
        table: CASH,
        list: "products",
        what: "item mall products",
        key: "unknown08",
        to: &[(&["name"], cash::cut_name), (&["text90"], cut)],
    },
];

/// A text column of the file.
pub(crate) struct Column {
    pub source: String,
    /// What the user knows it as: the first field it goes to, or `bonus 3`.
    pub label: String,
    /// The fields it goes to, from the row.
    pub to: Vec<Path>,
    read: Read,
}

pub(crate) struct LanguageFile {
    place: &'static Place,
    pub columns: Vec<Column>,
    /// Each key once, with its texts as the table keeps them.
    pub rows: Vec<(Key, Vec<Text>)>,
}

fn field(name: &str) -> Step {
    Step::Field(name.to_owned())
}

fn bonus(stored: &[u8]) -> &[u8] {
    set_item::bonus_text(stored).unwrap_or_default()
}

impl LanguageFile {
    /// The file `name` for the list at `list` of a table of `schema_id`; refused when it is of another one.
    pub fn read(name: &str, bytes: &[u8], schema_id: [u8; 4], list: &[Step]) -> Result<Self> {
        let refuse = |why: String| Err(FormatError::invalid(format!("{name} {why}")));
        let files = match Ep8Format::of_name(name, CodePage::default()) {
            Some((format, true)) => format.texts,
            _ => None,
        };
        if files == Some("NpcQuestTrans") {
            return refuse(
                "cannot be matched with rows: the texts of NPCs and quests go by their place in the file and have no key"
                    .to_owned(),
            );
        }
        let Some(place) = PLACES.iter().find(|p| Some(p.files) == files) else {
            let files: Vec<&str> = PLACES.iter().map(|p| p.files).collect();
            return refuse(format!(
                "is not a language file of Episode 8: their names start with {}",
                files.join(", ")
            ));
        };
        let here = match list.first() {
            Some(Step::Field(name)) => name.as_str(),
            _ => "",
        };
        if (place.table, place.list) != (schema_id, here) {
            let own = PLACES
                .iter()
                .find(|p| (p.table, p.list) == (schema_id, here));
            let (this, advice) = match own {
                Some(p) => (p.what, format!(": choose a {} file", p.files)),
                None => (here, ", which takes no language file".to_owned()),
            };
            return refuse(format!(
                "has the texts of the {}, and this is the {this} list{advice}",
                place.what
            ));
        }
        if list.len() > 1 {
            return refuse(format!(
                "has the texts of all {0}: go back to the {0} list to import it",
                place.what
            ));
        }
        let spec = (place.spec)();
        let texts = spec.texts.iter().filter(|t| *t != CODE);
        let column = |(i, source): (usize, &String)| match place.to.get(i) {
            Some(&(to, read)) => Column {
                source: source.clone(),
                label: to[0].to_owned(),
                to: to.iter().map(|f| vec![field(f)]).collect(),
                read,
            },
            None => Column {
                source: source.clone(),
                label: format!("bonus {i}"),
                to: vec![vec![field("bonuses"), Step::Index(i - 1), field("text")]],
                read: bonus,
            },
        };
        let columns: Vec<Column> = texts.enumerate().map(column).collect();
        let rows = match texts_of(&Held::read(name.to_owned(), bytes), &spec) {
            Ok(rows) => rows,
            Err(e) => {
                return refuse(format!(
                    "cannot be read as the texts of the {}: {e}",
                    place.what
                ));
            }
        };
        let kept = |(column, text): (&Column, &Text)| (column.read)(&with_nul(text)).to_vec();
        let rows = rows.into_iter().map(|(key, texts)| {
            let texts = columns.iter().zip(&texts).map(kept).collect();
            (key, texts)
        });
        Ok(Self {
            place,
            rows: rows.collect(),
            columns,
        })
    }

    /// What the rows are found by, for the user.
    pub fn key(&self) -> &'static str {
        self.place.key
    }

    /// The key's columns in the file.
    pub fn key_columns(&self) -> &'static [&'static str] {
        (self.place.spec)().keys
    }

    /// `text` for a field that holds Unicode.
    pub fn unicode(&self, text: &[u8], page: CodePage) -> String {
        match self.place.table {
            MONS => monster::display(page, text),
            _ => page.decode_lossy(text),
        }
    }

    /// The rows of the table `root` by their key in the file. The empty rows a table has for the monsters and skill levels
    /// its file skips are left out: with a text in it, such a row would be saved as a new one.
    pub fn table_rows(&self, schema: &Schema, root: &Table) -> Result<HashMap<Key, Vec<Path>>> {
        let list = self.place.list;
        let mut out: HashMap<Key, Vec<Path>> = HashMap::new();
        let mut add = |key: Key, path: &[Step]| {
            out.entry(key)
                .or_default()
                .push([&[field(list)], path].concat());
        };
        for (i, row) in tables_of(schema, root, list)?.iter().enumerate() {
            let int = |name: &str| int_of(schema, row, name).map(|n| n as i64);
            let at = [Step::Index(i)];
            match self.place.table {
                ITEM => {
                    let key = int("key")?;
                    add(vec![key >> 8, key & 0xFF], &at);
                }
                SKIL => {
                    let id = int("id")?;
                    for (l, level) in tables_of(schema, row, "levels")?.iter().enumerate() {
                        if !is_empty(schema, level, &["id", "level"])? {
                            let at = [Step::Index(i), field("levels"), Step::Index(l)];
                            add(vec![id, l as i64 + 1], &at);
                        }
                    }
                }
                MONS if is_empty(schema, row, &[])? => {}
                MONS => add(vec![i as i64], &at),
                _ => add(vec![int(self.place.key)?], &at),
            }
        }
        Ok(out)
    }
}

/// Whether a row holds nothing but the fields `but`.
fn is_empty(schema: &Schema, row: &Table, but: &[&str]) -> Result<bool> {
    let fields = schema.object(row.object)?.fields.iter();
    Ok(fields.zip(&row.fields).all(|(field, value)| match value {
        None => true,
        Some(Value::Scalar(s)) => {
            but.contains(&field.name.as_str())
                || s.equals_default(field.default_integer, field.default_real)
        }
        Some(Value::String(b) | Value::Vector(Vector::Scalars { bytes: b, .. })) => {
            b.iter().all(|&b| b == 0)
        }
        Some(_) => false,
    }))
}
