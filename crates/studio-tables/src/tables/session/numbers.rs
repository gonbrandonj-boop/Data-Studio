//! The number a new row gets by itself: the one after the highest, else the first gap; in a list whose rows are found by
//! their place, that place. It is worked out when the row is made, over the rows as they are then (the unsaved ones too),
//! so a number taken meanwhile is never given twice. What the form shows and what the row gets are worked out here alike.

use std::collections::HashSet;

use serde::Serialize;

use super::npcs::known_group;
use super::{At, Result, Session, Step, refuse, resolve_container};
use crate::fb::{Object, Table, Value, Vector};
use crate::tables::cells::range;
use crate::tables::ep8_checks;
use crate::tables::rules::{FieldKind, Identity, RootRules};
use crate::tables::text::show_codepage;

/// The server file whose rows are numbered from 0 (`online_prize.rs`). A list counts from 1 unless a row of it is 0.
const FROM_ZERO: &str = "iOTP";
/// The client's longest product code that can match (rules.rs, CASH `code`).
const CODE_MOST: usize = 21;

/// The column of an old item mall's goods id.
pub(super) const GOODS_ID: &str = "unknown08";

/// The number or code a new row of a list gets, and the ones that may be chosen instead.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextNumber {
    /// The column it is in, or `row` for a place no column holds.
    pub field: &'static str,
    /// Empty when there is none to give: `why` says it, and one is chosen.
    pub id: String,
    /// The lowest and the highest that may be chosen; of a code, how long it may be.
    pub least: u64,
    pub most: u64,
    /// It is a text (a product's code).
    pub code: bool,
    /// It is the row's place in the list: nothing else can be chosen.
    pub place: bool,
    /// The columns the new row shares with others, where several number a row together ("set 4").
    pub within: String,
    /// The row it shares them with; `None` when that group is full and this is the next one.
    pub follows: Option<usize>,
    pub why: Option<String>,
    /// The rows whose numbers are taken.
    pub taken: Vec<Taken>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Taken {
    pub row: usize,
    pub key: String,
    pub name: Option<String>,
}

/// What a new row is keyed by when it is not the next free one; it is checked before.
pub(super) enum Chosen {
    /// The whole key or id.
    Key(u64),
    /// Every column that numbers the row.
    Columns(Vec<(&'static str, u64)>),
    Code(Vec<u8>),
}

/// What the numbers of a pasted record say of its new row.
#[derive(Default)]
pub(super) struct Pasted {
    /// Its own, which no row has.
    pub own: Option<Chosen>,
    /// Else the group it gets its next free one in: a key of it, or the columns it shares. Neither: the group of the row
    /// it goes after.
    pub like: Option<u64>,
    pub shared: Option<Vec<(&'static str, u64)>>,
    /// Why it has not its own, when it came with one.
    pub why: Option<String>,
}

/// A key that holds a group and a number in it: an item's type and id, an NPC's kind and id.
pub(super) struct Packed {
    bits: u32,
    /// The highest number in a group; the lowest is 1.
    most: u64,
    /// What the group and the number are called.
    pub names: [&'static str; 2],
}

/// What numbers a new row: the values it shares with others, then its own.
pub(super) struct Numbers {
    shared: Vec<(&'static str, u64)>,
    own: (&'static str, u64),
    /// What the key column holds: the number, with its group in a [`Packed`] key.
    pub stored: u64,
    least: u64,
    most: u64,
    follows: Option<usize>,
}

impl Numbers {
    /// The columns that hold them.
    pub fn columns(self) -> Vec<(&'static str, u64)> {
        self.shared.into_iter().chain([self.own]).collect()
    }
}

/// The number after the highest of `taken`, else the first gap.
pub(in crate::tables) fn free(taken: &HashSet<u64>, least: u64, most: u64) -> Option<u64> {
    let after = taken.iter().max().map_or(least, |n| n.saturating_add(1));
    (after.max(least)..=most)
        .chain(least..=most)
        .find(|n| !taken.contains(n))
}

/// A code's bytes up to its end.
fn code_of(row: &Table, fi: usize) -> &[u8] {
    match row.fields[fi].as_ref() {
        Some(Value::Vector(Vector::Scalars { bytes, .. })) => {
            &bytes[..bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len())]
        }
        _ => &[],
    }
}

/// The row a new one at `index` (the end when `None`) of a list of `len` goes after and takes its group from; the first
/// one has the row it goes before.
pub(super) fn source_row(len: usize, index: Option<usize>) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(index.unwrap_or(len).saturating_sub(1).min(last))
}

impl Session {
    /// The goods id of a new product of `list`, when that is Episode 8's item mall ([`ep8_checks`]): its game finds a
    /// product by it.
    pub(super) fn new_goods_id(&self, list: &[Step]) -> Result<Option<u64>> {
        let mall = |r: &RootRules| self.rules.is_some_and(|own| std::ptr::eq(own, r));
        if !ep8_checks::rules(b"CASH").is_some_and(mall) || list.len() != 1 {
            return Ok(None);
        }
        let ids = self.scalars_of(list, GOODS_ID)?;
        let rows = ids.len();
        Ok(ep8_checks::goods_id(&ids.into_iter().collect(), rows))
    }

    fn rules_are(&self, schema_id: &str) -> bool {
        self.rules.is_some_and(|r| r.schema_id == schema_id)
    }

    /// Whether the rows of `list` are the levels of a country's kills: `slot` is their place.
    pub(super) fn kill_levels(&self, list: &[Step]) -> bool {
        self.rules_are("KILL") && matches!(list.last(), Some(Step::Field(f)) if f == "levels")
    }

    /// The column in which a row of `list` says its place again, and the first place's number.
    pub(super) fn place_column(&self, list: &[Step]) -> Option<(&'static str, u64)> {
        match self.list_policy(list) {
            (true, Some(Identity::IdIsPosition { field })) => Some((field, 1)),
            (true, _) if self.kill_levels(list) => Some(("slot", 0)),
            (true, _) if self.rules_are("iMAI") => Some(("id", 0)),
            _ => None,
        }
    }

    /// Whether `list` is the NPC actor table's NPCs: keyed as NPCs are, but each found by its key, so in any group
    /// and order.
    pub(super) fn actors(&self, list: &[Step]) -> bool {
        self.rules_are("NACT") && matches!(list, [Step::Field(f)] if f == "actors")
    }

    pub(super) fn packed(&self, list: &[Step]) -> Option<Packed> {
        let [Step::Field(name)] = list else {
            return None;
        };
        let npcs = |id| Packed {
            bits: 16,
            most: 0xFFFF,
            names: ["type", id],
        };
        match (self.rules?.schema_id, name.as_str()) {
            ("ITEM", "items") | ("NPCQ", "item_links") => Some(Packed {
                bits: 8,
                most: 0xFF,
                names: ["type", "type_id"],
            }),
            ("NPCQ", "npcs") => Some(npcs("template_id")),
            ("NACT", "actors") => Some(npcs("id")),
            _ => None,
        }
    }

    /// The columns of `list` that number a row, its own the last; `None` where a row's number is its place or it has none.
    pub(super) fn number_columns(&self, list: &[Step]) -> Option<Vec<&'static str>> {
        let fields = match self.list_policy(list) {
            (
                true,
                Some(
                    Identity::UniqueKey { field }
                    | Identity::FirstMatchId { field }
                    | Identity::LastMatchId { field },
                ),
            ) => vec![field],
            (true, Some(Identity::Together { fields })) => fields.to_vec(),
            // Lists of the server's files whose rows have a number that finds nothing by itself.
            (true, None | Some(Identity::Free)) => match self.rules?.schema_id {
                "iCHS" => vec!["slot"],
                "iOBL" => vec!["number"],
                _ => return None,
            },
            _ => return None,
        };
        let object = self.schema().object(self.list_object(list).ok()?).ok()?;
        let whole = |name: &&str| {
            let at = object.field_index(name);
            at.is_some_and(|fi| range(object.fields[fi].ty.base).is_some())
        };
        fields.iter().all(whole).then_some(fields)
    }

    /// The column of a product's code.
    fn code_column(&self, list: &[Step]) -> Option<&'static str> {
        match self.list_policy(list) {
            (true, Some(Identity::FirstMatchText { field })) if self.rules_are("CASH") => {
                Some(field)
            }
            _ => None,
        }
    }

    /// Whether a new row of `list` has its place as its number.
    fn by_place(&self, list: &[Step]) -> bool {
        matches!(
            self.list_policy(list),
            (
                true,
                Some(Identity::Position | Identity::IdIsPosition { .. })
            )
        )
    }

    /// Whether [`Session::next_number`] knows what a new row of `list` gets.
    pub(super) fn numbered(&self, list: &[Step]) -> bool {
        self.by_place(list)
            || self.code_column(list).is_some()
            || self.number_columns(list).is_some()
    }

    /// The lowest and highest number of the column `field`, of which `has` are there.
    fn number_span(&self, object: &Object, field: &str, has: &[u64]) -> (u64, u64) {
        let column = object.field_index(field).map(|fi| &object.fields[fi]);
        let most = match column.and_then(|f| self.field_kind(object, f)) {
            Some(FieldKind::UpTo(most)) => most as u64,
            // An item type is a byte.
            _ if self.rules_are("TRWP") => 0xFF,
            _ => column
                .and_then(|f| range(f.ty.base))
                .and_then(|(_, most)| u64::try_from(most).ok())
                .unwrap_or(0),
        };
        // The server opens no box of a set below 1001.
        let least = match object.short_name() {
            "RandomItemsSet" => 1001,
            // Races and classes count from 0.
            _ if matches!(field, "family" | "job") => 0,
            _ => u64::from(!self.rules_are(FROM_ZERO) && !has.contains(&0)),
        };
        (least, most)
    }

    /// The numbers of a new row of `list` after row `source`, or of the group of the key `like`; `None` where its rows
    /// have none of their own.
    pub(super) fn new_numbers(
        &self,
        list: &[Step],
        source: Option<usize>,
        like: Option<u64>,
    ) -> Result<Option<Numbers>> {
        if let Some(packed) = self.packed(list) {
            return self.packed_numbers(list, &packed, source, like).map(Some);
        }
        let Some(mut columns) = self.number_columns(list) else {
            return Ok(None);
        };
        let Some(own) = columns.pop() else {
            return Ok(None);
        };
        let object = self.schema().object(self.list_object(list)?)?;
        let mut shared = Vec::new();
        for field in &columns {
            let all = self.scalars_of(list, field)?;
            let of_source = source.and_then(|s| all.get(s).copied());
            shared.push((
                *field,
                of_source.unwrap_or_else(|| self.number_span(object, field, &all).0),
            ));
        }
        let all = self.scalars_of(list, own)?;
        let (least, most) = self.number_span(object, own, &all);
        let numbers = |shared, n, follows| Numbers {
            shared,
            own: (own, n),
            stored: n,
            least,
            most,
            follows,
        };
        if let Some(n) = free(&self.values_in(list, &shared, own)?, least, most) {
            let follows = source.filter(|_| !shared.is_empty());
            return Ok(Some(numbers(shared, n, follows)));
        }
        // All of its group are there: the first of the next group (a set whose 13 effects are there: the next set).
        if let Some((field, _)) = shared.pop() {
            let has = self.scalars_of(list, field)?;
            let (low, high) = self.number_span(object, field, &has);
            if let Some(n) = free(&self.values_in(list, &shared, field)?, low, high) {
                shared.push((field, n));
                return Ok(Some(numbers(shared, least, None)));
            }
        }
        Err(refuse(format!(
            "every {own} from {least} to {most} is taken: remove a row you do not need"
        )))
    }

    /// The next number in the group of the `shared` values; a full group is refused, never left.
    pub(super) fn next_in(
        &self,
        list: &[Step],
        mut shared: Vec<(&'static str, u64)>,
    ) -> Result<Chosen> {
        let own = self.number_columns(list).and_then(|mut c| c.pop());
        let own = own.ok_or_else(|| refuse("the rows of this list have no number"))?;
        let object = self.schema().object(self.list_object(list)?)?;
        let (least, most) = self.number_span(object, own, &self.scalars_of(list, own)?);
        let Some(n) = free(&self.values_in(list, &shared, own)?, least, most) else {
            let of: Vec<_> = shared.iter().map(|(f, n)| format!(" of {f} {n}")).collect();
            return Err(refuse(format!(
                "every {own}{} is taken ({least} to {most}): remove a row you do not need",
                of.concat()
            )));
        };
        shared.push((own, n));
        Ok(Chosen::Columns(shared))
    }

    fn packed_numbers(
        &self,
        list: &[Step],
        packed: &Packed,
        source: Option<usize>,
        like: Option<u64>,
    ) -> Result<Numbers> {
        let Packed { bits, most, names } = *packed;
        let keys = self.scalars_of(list, "key")?;
        let npcs = bits == 16;
        let of = like.or_else(|| source.and_then(|s| keys.get(s).copied()));
        let mut group = of.map_or(1, |key| key >> bits);
        if self.npc_list(list) {
            group = known_group(group)?;
        }
        let in_group = keys.iter().filter(|key| **key >> bits == group);
        let mut taken: HashSet<u64> = in_group.map(|key| key & most).collect();
        // NpcQuest finds an NPC by its place in the group (npcs.rs): no gap is filled.
        if self.npc_list(list)
            && let Some(&last) = taken.iter().max()
        {
            taken = (1..=last).collect();
        }
        let n = free(&taken, 1, most).ok_or_else(|| {
            refuse(match npcs {
                true => format!("NPC group {group} has no free place: the last is {most}"),
                false => format!(
                    "every id of item type {group} is taken (1 to 255): reuse an item you do not need (Names: No name lists the ??? ones), or select an item of another type first"
                ),
            })
        })?;
        Ok(Numbers {
            shared: vec![(names[0], group)],
            own: (names[1], n),
            stored: group << bits | n,
            least: 1,
            most,
            follows: source.filter(|s| keys.get(*s).is_some_and(|key| key >> bits == group)),
        })
    }

    /// The values of `field` in the rows that have the `shared` ones.
    fn values_in(
        &self,
        list: &[Step],
        shared: &[(&'static str, u64)],
        field: &str,
    ) -> Result<HashSet<u64>> {
        let rows = self.rows_sharing(list, shared)?;
        let all = self.scalars_of(list, field)?;
        Ok(rows.into_iter().map(|row| all[row]).collect())
    }

    /// The rows that have the `shared` values.
    fn rows_sharing(&self, list: &[Step], shared: &[(&'static str, u64)]) -> Result<Vec<usize>> {
        let mut rows: Vec<usize> = (0..self.rows_of(list)?.len()).collect();
        for (field, value) in shared {
            let all = self.scalars_of(list, field)?;
            rows.retain(|&row| all[row] == *value);
        }
        Ok(rows)
    }

    /// The number a new row of `list` at `index` (the end when `None`) gets, of the group of the key `like` when there is
    /// one, for a form that shows it and lets another be chosen.
    pub fn next_number(
        &self,
        list: &[Step],
        index: Option<usize>,
        like: Option<u64>,
    ) -> Result<NextNumber> {
        self.require_editable()?;
        if self.by_place(list) {
            let len = match resolve_container(self.schema(), &self.doc.root, list)? {
                At::Vector(v) => v.len(self.vector_struct_size(v)) as u64,
                _ => return Err(refuse("not a list")),
            };
            let (field, first) = self.place_column(list).unwrap_or(("row", 0));
            return Ok(at_place(field, len + first, String::new()));
        }
        let source = source_row(self.rows_of(list)?.len(), index);
        if let Some(field) = self.code_column(list) {
            return self.next_product(list, field, source);
        }
        let Some(n) = self.new_numbers(list, source, like)? else {
            return Err(refuse("the rows of this list have no number to choose"));
        };
        let within: Vec<_> = n.shared.iter().map(|(f, n)| format!("{f} {n}")).collect();
        let within = within.join(", ");
        if self.npc_list(list) {
            return Ok(at_place("id", n.own.1, within));
        }
        let rows = self.rows_of(list)?;
        let taken: Vec<(usize, u64)> = match self.packed(list) {
            Some(Packed { bits, most, .. }) => {
                let keys = self.scalars_of(list, "key")?.into_iter().enumerate();
                keys.filter(|(_, key)| key >> bits == n.stored >> bits)
                    .map(|(row, key)| (row, key & most))
                    .collect()
            }
            None => {
                let all = self.scalars_of(list, n.own.0)?;
                let rows = self.rows_sharing(list, &n.shared)?.into_iter();
                rows.map(|row| (row, all[row])).collect()
            }
        };
        let named = |(row, key): (usize, u64)| Taken {
            row,
            key: key.to_string(),
            name: self.name_of(list, &rows[row]),
        };
        // A quest link has no form that asks for the item's type.
        let links = self.rules_are("NPCQ");
        let how = "For an item of another type, type its key in the new row: type × 256 + Type ID";
        Ok(NextNumber {
            least: n.least,
            most: n.most,
            place: false,
            follows: n.follows,
            why: links.then(|| how.to_owned()),
            taken: taken.into_iter().map(named).collect(),
            ..at_place(n.own.0, n.own.1, within)
        })
    }

    fn next_product(
        &self,
        list: &[Step],
        field: &'static str,
        source: Option<usize>,
    ) -> Result<NextNumber> {
        let next = self.next_code(list, field, source)?;
        let shown = |code: &[u8]| show_codepage(code, self.code_page);
        let fi = self.column_index(list, field)?;
        let taken = self
            .rows_of(list)?
            .iter()
            .enumerate()
            .map(|(row, t)| Taken {
                row,
                key: shown(code_of(t, fi)),
                name: self.name_of(list, t),
            });
        Ok(NextNumber {
            id: next.as_deref().map(shown).unwrap_or_default(),
            least: 1,
            most: CODE_MOST as u64,
            code: true,
            place: false,
            why: next.err(),
            taken: taken.filter(|t| !t.key.is_empty()).collect(),
            ..at_place(field, 0, String::new())
        })
    }

    fn column_index(&self, list: &[Step], field: &str) -> Result<usize> {
        let object = self.schema().object(self.list_object(list)?)?;
        let at = object.field_index(field);
        at.ok_or_else(|| refuse(format!("no field {field}")))
    }

    /// [`Session::insert_row`] of an empty row at `index` with the number or code `key`, which must be free. `like`: as in
    /// [`Session::next_number`].
    pub fn insert_number(
        &mut self,
        list: &[Step],
        index: Option<usize>,
        like: Option<u64>,
        key: &str,
    ) -> Result<usize> {
        let next = self.next_number(list, index, like)?;
        let key = key.trim();
        if next.place {
            return Err(refuse(format!(
                "a new row's {} is its place in the list: it cannot be chosen",
                next.field
            )));
        }
        let is = |t: &&Taken| match next.code {
            true => t.key.eq_ignore_ascii_case(key),
            false => t.key.parse::<u64>().ok() == key.parse().ok(),
        };
        if let Some(by) = next.taken.iter().find(is) {
            let row = || format!("row {}", by.row);
            return Err(refuse(format!(
                "{} {key} is taken by {}",
                next.field,
                by.name.clone().unwrap_or_else(row)
            )));
        }
        let chosen = match next.code {
            true => {
                let code = self.code_page.encode_exact(key)?;
                if !(1..=CODE_MOST).contains(&code.len()) || code.contains(&0) {
                    return Err(refuse(format!(
                        "{} is 1 to {CODE_MOST} letters long",
                        next.field
                    )));
                }
                Chosen::Code(code)
            }
            false => {
                let number = key.parse::<u64>().ok();
                let number = number.filter(|n| (next.least..=next.most).contains(n));
                let number = number.ok_or_else(|| {
                    refuse(format!("{} is {} to {}", next.field, next.least, next.most))
                })?;
                let source = source_row(self.rows_of(list)?.len(), index);
                let mut numbers = self
                    .new_numbers(list, source, like)?
                    .ok_or_else(|| refuse("the rows of this list have no number to choose"))?;
                match self.packed(list) {
                    Some(packed) => Chosen::Key(numbers.stored & !packed.most | number),
                    None => {
                        numbers.own.1 = number;
                        Chosen::Columns(numbers.columns())
                    }
                }
            }
        };
        let (at, edit) = self.insert_keyed(list, index, None, like, Some(chosen))?;
        self.commit(edit)?;
        Ok(at)
    }

    /// What the numbers of a pasted record (`cell` gives a column's text) say of its new row in `list` as it is now.
    pub(super) fn pasted(
        &self,
        list: &[Step],
        cell: impl Fn(&str) -> Option<String>,
    ) -> Result<Pasted> {
        let why = |what: String, number: bool| match number {
            true => format!("{what} is taken"),
            false => format!("{what} cannot be used here"),
        };
        if let Some(field) = self.code_column(list) {
            let Some(code) = cell(field).filter(|c| !c.is_empty()) else {
                return Ok(Pasted::default());
            };
            let fi = self.column_index(list, field)?;
            let bytes = self.code_page.encode_exact(&code).ok();
            let bytes = bytes.filter(|b| b.len() <= CODE_MOST && !b.contains(&0));
            let rows = self.rows_of(list)?;
            let has = |b: &Vec<u8>| rows.iter().any(|r| code_of(r, fi).eq_ignore_ascii_case(b));
            let fits = bytes.is_some();
            return Ok(match bytes.filter(|b| !has(b)) {
                Some(code) => Pasted {
                    own: Some(Chosen::Code(code)),
                    ..Pasted::default()
                },
                None => Pasted {
                    why: Some(why(format!("{field} {code}"), fits)),
                    ..Pasted::default()
                },
            });
        }
        if let Some(Packed { bits, most, names }) = self.packed(list) {
            // NpcQuest finds an NPC by its place: it goes on in the group of the row it goes after.
            let text = cell("key").filter(|c| !c.trim().is_empty() && !self.npc_list(list));
            let Some(text) = text else {
                return Ok(Pasted::default());
            };
            let key = text.trim().parse::<u64>().ok();
            // Below one group or past the last, it says nothing about the group.
            let Some(key) = key.filter(|key| (1..=most).contains(&(key >> bits))) else {
                return Ok(Pasted {
                    why: Some(why(format!("key {text}"), false)),
                    ..Pasted::default()
                });
            };
            let number = key & most;
            if number > 0 && !self.scalars_of(list, "key")?.contains(&key) {
                return Ok(Pasted {
                    own: Some(Chosen::Key(key)),
                    ..Pasted::default()
                });
            }
            let what = format!("{} {}, {} {number}", names[0], key >> bits, names[1]);
            return Ok(Pasted {
                like: Some(key),
                why: Some(why(what, number > 0)),
                ..Pasted::default()
            });
        }
        let Some(columns) = self.number_columns(list) else {
            return Ok(Pasted::default());
        };
        let object = self.schema().object(self.list_object(list)?)?;
        let (mut numbers, mut texts) = (Vec::new(), Vec::new());
        for field in &columns {
            let (least, most) = self.number_span(object, field, &self.scalars_of(list, field)?);
            let text = cell(field).filter(|c| !c.trim().is_empty());
            let number = text.as_ref().and_then(|t| t.trim().parse::<u64>().ok());
            numbers.push(
                number
                    .filter(|n| (least..=most).contains(n))
                    .map(|n| (*field, n)),
            );
            texts.extend(text.map(|t| format!("{field} {t}")));
        }
        let all: Option<Vec<_>> = numbers.iter().copied().collect();
        let fits = all.is_some();
        if let Some(all) = all
            && self.rows_sharing(list, &all)?.is_empty()
        {
            return Ok(Pasted {
                own: Some(Chosen::Columns(all)),
                ..Pasted::default()
            });
        }
        numbers.pop();
        Ok(Pasted {
            shared: numbers.into_iter().collect(),
            why: (texts.len() == columns.len()).then(|| why(texts.join(", "), fits)),
            ..Pasted::default()
        })
    }

    /// The code after the one of row `source` (its last digits counted up, as wide as before) that no row has, or why
    /// there is none. Two codes that differ only in their case are two to the client and the server, but one to the
    /// portal (`ItemMall.php:157,180`): such a one is not given.
    pub(super) fn next_code(
        &self,
        list: &[Step],
        field: &str,
        source: Option<usize>,
    ) -> Result<std::result::Result<Vec<u8>, String>> {
        let fi = self.column_index(list, field)?;
        let rows = self.rows_of(list)?;
        let code = source
            .and_then(|s| rows.get(s))
            .map_or(&[][..], |row| code_of(row, fi));
        let shown = |code: &[u8]| show_codepage(code, self.code_page);
        let digits = code.iter().rev().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return Ok(Err(match code {
                [] => "There is no code before it to count on from".to_owned(),
                _ => format!(
                    "The code before it, {}, has no number at its end",
                    shown(code)
                ),
            }));
        }
        let (head, tail) = code.split_at(code.len() - digits);
        let mut n = std::str::from_utf8(tail)
            .ok()
            .and_then(|t| t.parse::<u64>().ok());
        let taken: HashSet<Vec<u8>> = rows
            .iter()
            .map(|row| code_of(row, fi).to_ascii_lowercase())
            .collect();
        while let Some(next) = n.and_then(|n| n.checked_add(1)) {
            let code = [head, format!("{next:0digits$}").as_bytes()].concat();
            if code.len() > CODE_MOST {
                return Ok(Err(format!(
                    "The next code, {}, is longer than {CODE_MOST} letters",
                    shown(&code)
                )));
            }
            if !taken.contains(&code.to_ascii_lowercase()) {
                return Ok(Ok(code));
            }
            n = Some(next);
        }
        Ok(Err(format!(
            "The number at the end of the code before it, {}, is too high to count on",
            shown(code)
        )))
    }

    /// Why the new row `row` of `list` has no code, when it has none.
    pub fn without_code(&self, list: &[Step], row: usize) -> Option<String> {
        let field = self.code_column(list)?;
        let fi = self.column_index(list, field).ok()?;
        if !code_of(self.rows_of(list).ok()?.get(row)?, fi).is_empty() {
            return None;
        }
        // The row it goes after; for the first one, the row after it.
        let source = row.checked_sub(1).unwrap_or(1);
        let why = self.next_code(list, field, Some(source)).ok()?.err()?;
        Some(format!("{why}: type its code"))
    }
}

/// The answer for a row whose number is its place.
fn at_place(field: &'static str, id: u64, within: String) -> NextNumber {
    NextNumber {
        field,
        id: id.to_string(),
        least: id,
        most: id,
        code: false,
        place: true,
        within,
        follows: None,
        why: None,
        taken: Vec::new(),
    }
}
