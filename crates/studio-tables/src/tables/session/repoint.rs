//! References written anew in many rows at once (the repair of references): each names another record from then on, or
//! none. A plan says what every one of them would write and changes nothing; the write is all of them or none, one
//! undo step. A reference is found as [`links::edges`](crate::tables::links::edges) gives its place, and is written
//! only while it still names the record the plan was made for.

use serde::{Deserialize, Serialize};

use super::{At, Edit, Inline, Path, Result, Session, Step, refuse, resolve};
use crate::tables::labels::{self, Formula, Held, RefRule, Target, Values};

/// What a step takes from a table besides its values: the steps to redo, and what counts as saved
/// ([`Session::before_step`]).
pub struct BeforeStep {
    redo: Vec<Edit>,
    saved: super::Saved,
    moved: (u64, Vec<(u64, u64)>),
    /// How many Undo steps the table had: a step made onto a full list takes the oldest one off it.
    depth: usize,
}

/// Why a place named twice in one repair is refused.
const TWICE: &str = "a reference is there twice";

/// One reference to write anew.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repoint {
    /// Its place, as [`Edge::path`](crate::tables::links::Edge::path) gives it.
    pub path: Path,
    pub target: Target,
    /// The key it names now: one that names another by then is left alone and said.
    pub from: u64,
    /// The key it shall name; `None`: nothing.
    pub to: Option<u64>,
}

/// What one [`Repoint`] writes: each field, or place of an id list, with its text before and after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repointed {
    pub fields: Vec<Rewritten>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rewritten {
    pub field: String,
    pub before: String,
    pub after: String,
}

/// A reference's place taken apart: its row, the rule's last field, and its place in an id list.
fn place_of(path: &[Step]) -> Result<(&[Step], &str, Option<usize>)> {
    let not_one = || refuse("that is not the place of a reference");
    match path {
        [row @ .., Step::Field(field), Step::Index(place)] if !row.is_empty() => {
            Ok((row, field, Some(*place)))
        }
        [row @ .., Step::Field(field)] if !row.is_empty() => Ok((row, field, None)),
        _ => Err(not_one()),
    }
}

impl Session {
    /// The rule of the reference at `path` and what its fields hold now.
    fn reference_at(&self, change: &Repoint) -> Result<(&'static RefRule, Vec<u64>)> {
        let schema = self.schema();
        let (row, field, place) = place_of(&change.path)?;
        let rules = self.rules.map_or(&[][..], |r| r.refs);
        let rule_of = |object: &str| {
            let is = |r: &&RefRule| {
                r.object == object && r.fields.last() == Some(&field) && r.target == change.target
            };
            rules.iter().find(is)
        };
        let none = || refuse("no rule of this table makes a reference of it");
        let (rule, held) = match resolve(schema, &self.doc.root, row)? {
            At::Table(t) => {
                let rule = rule_of(schema.object(t.object)?.short_name()).ok_or_else(none)?;
                let held = labels::held(schema, rule, |name| labels::table_values(schema, t, name));
                (rule, held)
            }
            At::Bytes(bytes, Inline::Struct(o)) => {
                let rule = rule_of(schema.object(o)?.short_name()).ok_or_else(none)?;
                let read = |name: &str| -> Option<Values> {
                    labels::struct_values(schema, o, bytes, name)
                };
                (rule, labels::held(schema, rule, read))
            }
            _ => return Err(refuse("that is not a row")),
        };
        let values = match (held, place) {
            (Some(Held::One(values)), None) => values,
            (Some(Held::Each(ids)), Some(place)) => {
                let id = ids.get(place).copied();
                vec![id.ok_or_else(|| refuse("the list is shorter than it was"))?]
            }
            _ => return Err(refuse("the reference is not where it was")),
        };
        Ok((rule, values))
    }

    /// The edit one [`Repoint`] is, and what it writes; refused in words when the reference names another record by
    /// now, cannot be written, or cannot name what is asked.
    fn repoint_edit(&self, change: &Repoint) -> Result<(Edit, Repointed)> {
        let (rule, values) = self.reference_at(change)?;
        let (row, _, place) = place_of(&change.path)?;
        let now = labels::key_of(rule.formula, &values);
        if let Formula::SetIdAt(_) | Formula::CostumeModel = rule.formula {
            if place.is_some() {
                return Err(refuse("the reference is not where it was"));
            }
            return self.repoint_part(change, rule, &values, now, row);
        }
        if now != Some(change.from) {
            return Err(refuse(match now {
                Some(now) => format!("it names {now} now, not {}", change.from),
                None => format!("it names nothing now, not {}", change.from),
            }));
        }
        let new = match change.to {
            Some(to) if to == change.from => return Err(refuse("it names that record already")),
            Some(to) => labels::values_of(rule.formula, to)
                .filter(|new| labels::key_of(rule.formula, new) == Some(to))
                .ok_or_else(|| refuse("this reference cannot name that record"))?,
            None => {
                // Nothing: zeros, where the studio reads zeros as no reference.
                let zeros = vec![0; values.len()];
                let read = labels::key_of(rule.formula, &zeros);
                if read.is_some_and(|key| !labels::is_sentinel(rule.target, key)) {
                    return Err(refuse(
                        "no value is known to mean nothing in this reference",
                    ));
                }
                zeros
            }
        };
        if new.len() != values.len() || (place.is_none() && new.len() != rule.fields.len()) {
            return Err(refuse("this reference cannot name that record"));
        }
        let list = &row[..row.len().saturating_sub(1)];
        let protected = self.protected_fields(list);
        if let Some(field) = rule.fields.iter().find(|f| protected.contains(f)) {
            return Err(refuse(format!(
                "{field} identifies the row: it is never rewritten"
            )));
        }
        let (mut edits, mut fields) = (Vec::new(), Vec::new());
        for (at, (before, after)) in values.iter().zip(&new).enumerate() {
            if before == after {
                continue;
            }
            let field = match place {
                Some(_) => rule.fields.last(),
                None => rule.fields.get(at),
            };
            let field = field.ok_or_else(|| refuse("the rule has no such field"))?;
            let mut path = row.to_vec();
            path.push(Step::Field((*field).to_owned()));
            path.extend(place.map(Step::Index));
            edits.push(self.edit_for(&path, &after.to_string())?);
            fields.push(Rewritten {
                field: match place {
                    Some(place) => format!("{field} {place}"),
                    None => (*field).to_owned(),
                },
                before: before.to_string(),
                after: after.to_string(),
            });
        }
        if edits.is_empty() {
            return Err(refuse("it holds those values already"));
        }
        Ok((Edit::Group(edits), Repointed { fields }))
    }

    /// [`Session::repoint_edit`] for a reference that is a part of what its fields hold: an item's set, two bytes of
    /// its record ([`Formula::SetIdAt`]), and a costume's model, which is the item's `model` while its `key` says
    /// what kind of item it is ([`Formula::CostumeModel`]). Only those two bytes, or `model`, are written: the rest
    /// of the record and the item's key stay as they are. `values` are what [`labels::key_of`] read `now` from.
    fn repoint_part(
        &self,
        change: &Repoint,
        rule: &'static RefRule,
        values: &[u64],
        now: Option<u64>,
        row: &[Step],
    ) -> Result<(Edit, Repointed)> {
        if now != Some(change.from) {
            return Err(refuse(match now {
                Some(now) => format!("it names {now} now, not {}", change.from),
                None => format!("it names nothing now, not {}", change.from),
            }));
        }
        let to = match change.to {
            Some(to) if to == change.from => return Err(refuse("it names that record already")),
            Some(0) => return Err(refuse("this reference cannot name that record")),
            Some(to) => to,
            None => 0,
        };
        let field = (rule.fields.last()).ok_or_else(|| refuse("the rule has no such field"))?;
        let list = &row[..row.len().saturating_sub(1)];
        if self.protected_fields(list).contains(field) {
            return Err(refuse(format!(
                "{field} identifies the row: it is never rewritten"
            )));
        }
        let at = |steps: &[Step]| [row, &[Step::Field((*field).to_owned())], steps].concat();
        // Each place written, with the number it holds afterwards.
        let places: Vec<(Vec<Step>, u64, u64)> = match rule.formula {
            Formula::SetIdAt(byte) => {
                if to > u64::from(u16::MAX) || values.len() < byte.saturating_add(2) {
                    return Err(refuse("this reference cannot name that record"));
                }
                let new = [to & 0xFF, to >> 8];
                let place = |i: usize| (at(&[Step::Index(byte + i)]), values[byte + i], new[i]);
                (0..2).map(place).filter(|p| p.1 != p.2).collect()
            }
            _ => vec![(at(&[]), change.from, to)],
        };
        let mut after = values.to_vec();
        match rule.formula {
            Formula::SetIdAt(byte) => {
                after[byte] = to & 0xFF;
                after[byte + 1] = to >> 8;
            }
            _ => after[1] = to,
        }
        // What is written reads back as the record asked for, or as nothing: a model too wide for its field, or a
        // number the formula reads otherwise, is refused before anything is written.
        if labels::key_of(rule.formula, &after) != change.to {
            return Err(refuse("this reference cannot name that record"));
        }
        let edits: Vec<Edit> = (places.iter())
            .map(|(path, _, new)| self.edit_for(path, &new.to_string()))
            .collect::<Result<_>>()?;
        if edits.is_empty() {
            return Err(refuse("it holds those values already"));
        }
        let fields = vec![Rewritten {
            field: match rule.formula {
                Formula::SetIdAt(byte) => format!("{field}, bytes {byte} and {}", byte + 1),
                _ => (*field).to_owned(),
            },
            before: change.from.to_string(),
            after: to.to_string(),
        }];
        Ok((Edit::Group(edits), Repointed { fields }))
    }

    /// What each of `changes` would write, or why it cannot be written: what [`Session::repoint`] refuses is refused
    /// here. Changes nothing.
    pub fn repoint_plan(&self, changes: &[Repoint]) -> Vec<std::result::Result<Repointed, String>> {
        let editable = self.require_editable().map_err(|e| e.to_string());
        let plan = |(at, change): (usize, &Repoint)| {
            editable.clone()?;
            if changes[..at].iter().any(|c| c.path == change.path) {
                return Err(TWICE.to_owned());
            }
            let planned = self.repoint_edit(change).map_err(|e| e.to_string())?;
            Ok(planned.1)
        };
        changes.iter().enumerate().map(plan).collect()
    }

    /// What the next step takes from the table besides its values, for [`Session::undo_for_good`].
    pub fn before_step(&self) -> BeforeStep {
        BeforeStep {
            redo: self.redo.clone(),
            saved: self.saved.clone(),
            moved: self.moved.clone(),
            depth: self.undo.len(),
        }
    }

    /// Takes back the step this caller just made, as a part of something that was then refused: an Undo that leaves
    /// the table's Redo steps and what counts as saved as they were `before` the step, so the refused whole cannot be
    /// made again in part and nothing else is lost by it. `false`: there was no step.
    pub fn undo_for_good(&mut self, before: BeforeStep) -> Result<bool> {
        let done = self.undo()?;
        if done {
            (self.redo, self.moved) = (before.redo, before.moved);
            // The step was made onto a full list of Undo steps: the oldest one fell off it and is not back, so
            // every depth is one less than it was. What counts as saved moves with it. Where the saved state was
            // the list's very bottom, it is below the list now, and the step's own making already keeps the edit
            // that fell off as the way from it: that stands.
            let fell_off = self.undo.len() < before.depth;
            let mut saved = before.saved;
            match (fell_off, saved.at.checked_sub(1)) {
                (false, _) => self.saved = saved,
                (true, Some(at)) => {
                    saved.at = at;
                    self.saved = saved;
                }
                (true, None) => {}
            }
        }
        Ok(done)
    }

    /// Writes every one of `changes` as one undo step, or none of them: the first that is refused refuses all, with
    /// its place. A place named twice is refused. Returns how many references were written.
    pub fn repoint(&mut self, changes: &[Repoint]) -> Result<usize> {
        self.require_editable()?;
        let mut group = Vec::with_capacity(changes.len());
        for (at, change) in changes.iter().enumerate() {
            if changes[..at].iter().any(|c| c.path == change.path) {
                return Err(refuse(format!("{TWICE}: nothing was written")));
            }
            let edit = self.repoint_edit(change).map_err(|e| {
                refuse(format!(
                    "{}: {e}. Nothing was written",
                    super::step_words::place(&change.path)
                ))
            })?;
            group.push(edit.0);
        }
        if group.is_empty() {
            return Ok(0);
        }
        self.commit(Edit::Group(group))?;
        Ok(changes.len())
    }
}
