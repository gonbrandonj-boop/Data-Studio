//! "Create new Item / Skill / Monster": what a new row of these lists may be, then the row itself, made as one undo step.
//! The game decides the key or id:
//! - an item's key is `type << 8 | id`, type and id 1 to 255: item.SData's group g is type g and its record i is id i + 1,
//!   a record past the 255th is unreachable, and only the group count's low byte is read.
//!   A new item takes a free id of the type chosen.
//! - a skill's id is its place + 1 and it has 15 levels; FindSkill looks only at
//!   group id - 1; the loader takes at most 4096 skills. A new skill is the last.
//! - a monster's id is its 0-based place, at most 65536 of them (the
//!   count's low word). A new monster is the last.
//!
//! An old server's monster (`monsterEx.SData`) takes the number after the highest.
//!
//! The client has no skill group or monster family to choose: a new skill or monster is of the kind of the one it copies.

use std::collections::BTreeMap;

use serde::Serialize;

use super::draft::FieldEdit;
use super::template::Template;
use super::{Edit, Element, Result, Session, Step, refuse};
use crate::fb::{Table, Value, Vector};
use crate::tables::item_types::base_item_type;
use crate::tables::labels::{self, LabelRule};
use crate::tables::path::{At, resolve_container};
use crate::tables::rules::Identity;

/// The ids of an item type: 1 to 255.
const ITEM_IDS: std::ops::RangeInclusive<u64> = 1..=255;
/// Skill.SData's limit and Monster.SData's (the count's low word).
const MOST_SKILLS: usize = 4096;
const MOST_MONSTERS: usize = 0x1_0000;
/// A skill level's own name ("X Lv3").
const LEVEL_NAME: LabelRule = LabelRule {
    path: &["name"],
    strip_suffix: None,
};

/// What a new row of a list may be.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRowPlan {
    /// Its key (an item: `type << 8 | id`) or id (a skill: its place + 1; a monster: its place) unless another is chosen.
    pub id: u64,
    /// The place it goes to (an item: in key order).
    pub at: usize,
    /// How many keys or ids are free for it: an item's free ids of its type; a skill or monster 1, or 0 when full.
    pub free: usize,
    /// The rows it may copy: an item's of its type, then those of the type it behaves as ([`base_item_type`]); any skill or
    /// monster.
    pub samples: Vec<Sample>,
    /// Item types in the list with their item counts, by type; empty for other lists.
    pub kinds: Vec<Kind>,
    /// Episode 6 or later: pets, wings and costumes may be made. The session holds Episode 4's and 5's 81-byte items
    /// widened to 134 (`item_ep5.rs`), so the command clears it for such a file (`SDataFormat::ep54`).
    pub newer: bool,
    /// What a template must be of to be used here (`Session::template_table`); the command fills it.
    pub of: String,
}

/// A row a new one may copy: its place, its key or id, its name.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub row: usize,
    pub key: u64,
    pub name: Option<String>,
    /// An item's `special`: what it does when used. The form offers the rows of one use (a random box) by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special: Option<u64>,
}

/// Where a new row's values come from, as its form names it.
#[derive(Debug, Clone, Copy)]
pub enum NewRowFrom<'a> {
    /// An empty row.
    Empty,
    /// A copy of the row at this place of the list.
    Row(usize),
    /// A kept template (`Session::template`); `older`: of Episode 4's and 5's items.
    Kept { template: &'a Template, older: bool },
}

/// An item type and how many items it has.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kind {
    pub kind: u64,
    pub count: usize,
    /// The uses (`special`) its items have other than none, each with how many items: the form lists the types that
    /// hold a use it creates by (a random box).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub specials: Vec<(u64, usize)>,
}

/// The lists that have a creation form.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Thing {
    Item,
    Skill,
    Monster,
    /// An old server's monster: its number is a value of its own, so a new one takes the next.
    ServerMonster,
}

impl Thing {
    /// Why a list of `len` of them takes no more (an item type's limit is its 255 ids, each a key of its own).
    pub(super) fn full(self, len: usize) -> Option<&'static str> {
        match self {
            Thing::Skill if len >= MOST_SKILLS => Some("Skill.SData holds at most 4096 skills"),
            Thing::Monster if len >= MOST_MONSTERS => {
                Some("Monster.SData holds at most 65536 monsters")
            }
            _ => None,
        }
    }
}

/// Where a new row's values come from.
pub(super) enum Source {
    Empty,
    Row(usize),
    Kept(Box<Table>),
}

/// A new row before it is made ([`Session::drafted`]).
pub(super) struct Drafted {
    pub id: u64,
    pub at: usize,
    pub insert: Edit,
    pub edits: Vec<FieldEdit>,
}

impl Session {
    pub(super) fn thing(&self, list: &[Step]) -> Result<Thing> {
        let schema = self.rules.map_or("", |r| r.schema_id);
        let field = match list {
            [Step::Field(f)] => f.as_str(),
            _ => "",
        };
        match (schema, field) {
            ("ITEM", "items") if self.item_list(list) => Ok(Thing::Item),
            ("SKIL", "skills" | "npc_skills") => Ok(Thing::Skill),
            ("MONS", "monsters") => Ok(Thing::Monster),
            ("MONX", "monsters") => Ok(Thing::ServerMonster),
            _ => Err(refuse("this list has no creation form")),
        }
    }

    /// The rows of the list of tables at `list`.
    pub(super) fn rows_of(&self, list: &[Step]) -> Result<&[Table]> {
        match resolve_container(self.schema(), &self.doc.root, list)? {
            At::Vector(Vector::Tables(rows)) => Ok(rows),
            _ => Err(refuse("not a list of tables")),
        }
    }

    /// A row's name by its list's label rule.
    pub(super) fn name_of(&self, list: &[Step], row: &Table) -> Option<String> {
        let rule = self.row_rule(list)?.label?;
        labels::row_name(self.schema(), row, &rule, self.code_page)
    }

    /// The item type an item of type `kind` behaves as.
    pub(super) fn base_kind(&self, kind: u64) -> u64 {
        u8::try_from(kind).map_or(kind, |k| base_item_type(self.schema(), k).into())
    }

    /// What a new row of `list` may be. `like`: the key of an item of the type wanted (required for items).
    pub fn new_row_plan(&self, list: &[Step], like: Option<u64>) -> Result<NewRowPlan> {
        let thing = self.thing(list)?;
        let rows = self.rows_of(list)?;
        if thing != Thing::Item {
            let len = rows.len();
            let first = u64::from(thing == Thing::Skill);
            let (ids, next) = match thing {
                Thing::ServerMonster => (
                    Some(self.scalars_of(list, "mobid")?),
                    self.new_numbers(list, None, None)?.map(|n| n.stored),
                ),
                _ => (None, None),
            };
            let sample = |(row, t): (usize, &Table)| Sample {
                row,
                key: (ids.as_ref()).map_or(row as u64 + first, |ids| ids[row]),
                name: self.name_of(list, t),
                special: None,
            };
            return Ok(NewRowPlan {
                id: next.unwrap_or(len as u64 + first),
                at: len,
                free: usize::from(thing.full(len).is_none()),
                samples: rows.iter().enumerate().map(sample).collect(),
                kinds: Vec::new(),
                newer: true,
                of: String::new(),
            });
        }
        let kind = item_type(like)?;
        let keys = self.scalars_of(list, "key")?;
        // A list without the column (none of the game's) has no uses to tell.
        let specials = self.scalars_of(list, "special").ok();
        let special = |row: usize| specials.as_ref().and_then(|s| s.get(row).copied());
        let mut kinds: BTreeMap<u64, (usize, BTreeMap<u64, usize>)> = BTreeMap::new();
        for (row, k) in keys.iter().enumerate() {
            let of = kinds.entry(k >> 8).or_default();
            of.0 += 1;
            if let Some(use_) = special(row).filter(|s| *s != 0) {
                *of.1.entry(use_).or_default() += 1;
            }
        }
        let taken = kinds.get(&kind).map_or(0, |k| k.0);
        let free = ITEM_IDS.count().saturating_sub(taken);
        let id = match free {
            0 => kind << 8,
            _ => self
                .new_numbers(list, None, Some(kind << 8))?
                .map_or(kind << 8, |n| n.stored),
        };
        let base = self.base_kind(kind);
        let samples = |of: u64| {
            let rows = rows.iter().zip(&keys).enumerate();
            rows.filter(move |(_, (_, k))| **k >> 8 == of)
                .map(|(row, (t, &key))| Sample {
                    row,
                    key,
                    name: self.name_of(list, t),
                    special: special(row),
                })
        };
        Ok(NewRowPlan {
            id,
            at: item_place(&keys, id),
            free,
            samples: samples(kind)
                .chain((base != kind).then(|| samples(base)).into_iter().flatten())
                .collect(),
            kinds: kinds
                .into_iter()
                .map(|(kind, (count, specials))| Kind {
                    kind,
                    count,
                    specials: specials.into_iter().collect(),
                })
                .collect(),
            newer: true,
            of: String::new(),
        })
    }

    /// Makes a new row of `list` as one undo step and returns its place: a copy of row `copy` (one of the plan's
    /// samples) or, with none, an empty row; with key `key` (an item's free key of its type; a skill's or monster's
    /// must be the plan's id), and named `name`. Nothing is added when anything is refused.
    pub fn create_row(
        &mut self,
        list: &[Step],
        like: Option<u64>,
        key: Option<u64>,
        copy: Option<usize>,
        name: &str,
    ) -> Result<usize> {
        self.create_row_with(list, like, key, copy, name, &[])
    }

    /// [`Session::create_row`] with `edits`, values typed for the new row, written in the same undo step as
    /// [`Session::set_fields`] writes them: a value that identifies the row, or is given twice (the name is given
    /// already), is refused and nothing is added.
    pub fn create_row_with(
        &mut self,
        list: &[Step],
        like: Option<u64>,
        key: Option<u64>,
        copy: Option<usize>,
        name: &str,
        edits: &[FieldEdit],
    ) -> Result<usize> {
        let source = copy.map_or(Source::Empty, Source::Row);
        self.create(list, like, key, source, name, edits)
    }

    /// [`Session::create_row`] with the values of a template (`Session::template`) of this table and item type.
    pub fn create_kept(
        &mut self,
        list: &[Step],
        like: Option<u64>,
        key: Option<u64>,
        template: &Template,
        older: bool,
        name: &str,
    ) -> Result<usize> {
        let kind = match self.thing(list)? {
            Thing::Item => item_type(like)?,
            _ => 0,
        };
        let row = self.kept_row(list, kind, template, older)?;
        self.create(list, like, key, Source::Kept(Box::new(row)), name, &[])
    }

    /// [`Session::create_row_with`] from any start a form names (`from`): a row, a kept template or an empty row.
    pub fn create_new(
        &mut self,
        list: &[Step],
        like: Option<u64>,
        key: Option<u64>,
        from: NewRowFrom<'_>,
        name: &str,
        edits: &[FieldEdit],
    ) -> Result<usize> {
        let source = self.source(list, like, from)?;
        self.create(list, like, key, source, name, edits)
    }

    /// The start `from` names, read: a template is refused here when it is of another table or item type.
    pub(super) fn source(
        &self,
        list: &[Step],
        like: Option<u64>,
        from: NewRowFrom<'_>,
    ) -> Result<Source> {
        Ok(match from {
            NewRowFrom::Empty => Source::Empty,
            NewRowFrom::Row(row) => Source::Row(row),
            NewRowFrom::Kept { template, older } => {
                let kind = match self.thing(list)? {
                    Thing::Item => item_type(like)?,
                    _ => 0,
                };
                Source::Kept(Box::new(self.kept_row(list, kind, template, older)?))
            }
        })
    }

    fn create(
        &mut self,
        list: &[Step],
        like: Option<u64>,
        key: Option<u64>,
        source: Source,
        name: &str,
        extra: &[FieldEdit],
    ) -> Result<usize> {
        self.require_editable()?;
        let Drafted {
            at, insert, edits, ..
        } = self.drafted(list, like, key, source, name, extra)?;
        self.keep_keys(&insert)?;
        let row = [list, &[Step::Index(at)]].concat();
        self.insert_then(at, insert, |s| {
            let group = (0..edits.len()).map(|i| s.draft_edit(&row, &edits, i));
            Ok(Edit::Group(group.collect::<Result<_>>()?))
        })
    }

    /// What making a new row comes to, with nothing changed yet: its key or id, its place, the insert, and the values
    /// written into it after (its name, then `extra`).
    pub(super) fn drafted(
        &self,
        list: &[Step],
        like: Option<u64>,
        key: Option<u64>,
        source: Source,
        name: &str,
        extra: &[FieldEdit],
    ) -> Result<Drafted> {
        let name = name.trim();
        if name.is_empty() {
            return Err(refuse("give it a name"));
        }
        let thing = self.thing(list)?;
        let plan = self.new_row_plan(list, like)?;
        self.may_create(thing, &plan, &source)?;
        let from = match &source {
            Source::Empty => None,
            Source::Row(row) => self.rows_of(list)?.get(*row),
            Source::Kept(t) => Some(&**t),
        };
        let mut edits = self.name_edits(list, thing, from, name)?;
        edits.extend(extra.iter().cloned());
        let (at, insert) = self.new_row(list, thing, &plan, like, key, source)?;
        Ok(Drafted {
            id: key.unwrap_or(plan.id),
            at,
            insert,
            edits,
        })
    }

    /// Refuses a full list, and a row to copy of another kind.
    fn may_create(&self, thing: Thing, plan: &NewRowPlan, source: &Source) -> Result<()> {
        if plan.free == 0 {
            return Err(refuse(thing.full(plan.at).unwrap_or(
                "every id of this item type is taken (1 to 255): reuse an item you do not need",
            )));
        }
        if let Source::Row(c) = source
            && !plan.samples.iter().any(|s| s.row == *c)
        {
            return Err(refuse(format!(
                "row {c} is not one to copy here: an item copies one of its own type"
            )));
        }
        if thing == Thing::Skill && matches!(source, Source::Empty) {
            return Err(refuse(
                "choose a skill to copy: a skill needs its 15 levels",
            ));
        }
        Ok(())
    }

    /// The insert of a new row, keyed, with the values of `source`, and its place.
    fn new_row(
        &self,
        list: &[Step],
        thing: Thing,
        plan: &NewRowPlan,
        like: Option<u64>,
        key: Option<u64>,
        source: Source,
    ) -> Result<(usize, Edit)> {
        let key = key.unwrap_or(plan.id);
        match thing {
            Thing::Item => self.free_item_key(list, plan, key)?,
            _ if key != plan.id => {
                return Err(refuse(format!(
                    "the id is the place in the list: a new one is {}",
                    plan.id
                )));
            }
            _ => {}
        }
        let place = match thing {
            Thing::Item => item_place(&self.scalars_of(list, "key")?, key),
            _ => plan.at,
        };
        let copy = match source {
            Source::Row(row) => Some(row),
            _ => None,
        };
        let (at, mut insert) = self.insert_edit(list, Some(place), copy, like)?;
        if let (
            Source::Kept(mut kept),
            Edit::Insert {
                element: Element::Table(t),
                ..
            },
        ) = (source, &mut insert)
        {
            kept.made_from = t.made_from;
            if let Some(Identity::IdIsPosition { field } | Identity::FirstMatchId { field }) =
                self.list_policy(list).1
            {
                self.set_table_scalar(&mut kept, field, key)?;
            }
            if let Some(inner) = self.row_rule(list).and_then(|r| r.inner) {
                self.set_inner_ids(&mut kept, &inner, key)?;
            }
            *t = *kept;
        }
        // insert_edit keys a copy by its source's type; the key chosen is of the same type (checked above).
        if thing == Thing::Item
            && let Edit::Insert {
                element: Element::Table(t),
                ..
            } = &mut insert
        {
            self.set_table_scalar(t, "key", key)?;
            self.set_item_ids(t, key)?;
        }
        Ok((at, insert))
    }

    /// Refuses an item key that is not a free id of the plan's type.
    fn free_item_key(&self, list: &[Step], plan: &NewRowPlan, key: u64) -> Result<()> {
        let (kind, id) = (key >> 8, key & 0xFF);
        if kind != plan.id >> 8 || !ITEM_IDS.contains(&id) {
            return Err(refuse(format!(
                "an item of type {} has an id from 1 to 255",
                plan.id >> 8
            )));
        }
        if self.scalars_of(list, "key")?.contains(&key) {
            return Err(refuse(format!("item {kind}:{id} exists already")));
        }
        Ok(())
    }

    /// The edits that give a new row its name: an item's tooltip name (its twin `name` follows, draft.rs), a monster's
    /// name, each level of a skill named as the copied one's is ("X Lv3" becomes "<name> Lv3").
    fn name_edits(
        &self,
        list: &[Step],
        thing: Thing,
        source: Option<&Table>,
        name: &str,
    ) -> Result<Vec<FieldEdit>> {
        let field = |f: &str| Step::Field(f.to_owned());
        if thing != Thing::Skill {
            let object = self.schema().object(self.list_object(list)?)?;
            let own = ["name_text", "display_name", "name", "mobname"]
                .into_iter()
                .find(|f| object.field_index(f).is_some());
            return Ok(own
                .map(|f| FieldEdit {
                    path: vec![field(f)],
                    text: name.to_owned(),
                })
                .into_iter()
                .collect());
        }
        let Some(source) = source else {
            return Ok(Vec::new());
        };
        let fi = self.schema().object(source.object)?.field_index("levels");
        let levels = match fi.and_then(|fi| source.fields[fi].as_ref()) {
            Some(Value::Vector(Vector::Tables(levels))) => levels.as_slice(),
            _ => &[],
        };
        let base = self.name_of(list, source).unwrap_or_default();
        Ok(levels
            .iter()
            .enumerate()
            .map(|(k, level)| {
                let old = labels::row_name(self.schema(), level, &LEVEL_NAME, self.code_page);
                let rest = match old.as_deref().and_then(|o| o.strip_prefix(base.as_str())) {
                    Some(rest) if !base.is_empty() => rest,
                    _ => "",
                };
                FieldEdit {
                    path: vec![field("levels"), Step::Index(k), field("name")],
                    text: format!("{name}{rest}"),
                }
            })
            .collect())
    }
}

/// Where an item of key `key` goes: before the first with a higher key. Items stay in ascending key order, as tables
/// keep them, and item.SData's records stand by id.
pub(super) fn item_place(keys: &[u64], key: u64) -> usize {
    keys.iter().position(|k| *k > key).unwrap_or(keys.len())
}

/// The type of the item `like`: 1 to 255.
fn item_type(like: Option<u64>) -> Result<u64> {
    let kind = like.ok_or_else(|| refuse("choose the item type first"))? >> 8;
    if !(1..=255).contains(&kind) {
        return Err(refuse(format!(
            "item type {kind} is none of item.SData's 1 to 255"
        )));
    }
    Ok(kind)
}
