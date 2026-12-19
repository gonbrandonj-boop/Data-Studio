//! Writes a [`Value`] tree back to a FlatBuffers buffer with the C++-compatible [`Builder`].
//!
//! Present fields are always written, so a field that was present with its default value stays present and an absent one
//! stays absent. Objects are created in the source buffer's order, and fields added in it. An object with no source
//! position (a new or replaced value) is created right after its previous sibling in declared order, or just before the
//! next one, and a new field is added at its declared place among the others.

use super::builder::{Builder, Offset};
use super::schema::Schema;
use super::value::{Table, Value, Vector};
use crate::error::{FormatError, Result};

/// One step of an encoder's creation order for a table's children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Make {
    /// Create the elements of this vector field (each string or table), but not the vector itself yet.
    Elements(&'static str),
    /// Create this field's child object (string, vector or table).
    Child(&'static str),
}

/// Creation orders of hand-written client encoders, by table short name: used for children that have no source
/// position (new or replaced values); children not named follow in declared order.
pub type Recipes<'a> = &'a [(&'a str, &'a [Make])];

/// Encodes `root` as a finished buffer, new objects in the order `recipes` name.
pub fn encode_root(schema: &Schema, root: &Table, recipes: Recipes<'_>) -> Result<Vec<u8>> {
    let mut plan = Plan {
        schema,
        nodes: Vec::new(),
        recipes,
    };
    let root_id = plan.add_table(root, 0)?;
    let mut emit = Emitter {
        plan: &plan,
        builder: Builder::new(),
        offsets: vec![None; plan.nodes.len()],
    };
    {
        let mut ranked: Vec<((usize, i64), usize)> = plan
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(id, n)| n.key.map(|k| (k, id)))
            .collect();
        // Creation order: descending source position; at one position, the earlier tie first.
        ranked.sort_by(|a, b| {
            b.0.0
                .cmp(&a.0.0)
                .then(a.0.1.cmp(&b.0.1))
                .then(a.1.cmp(&b.1))
        });
        for (_, id) in ranked {
            emit.ensure(id)?;
        }
    }
    let offset = emit.ensure(root_id)?;
    emit.builder.finish(offset)
}

enum Kind<'a> {
    /// A table and, per field, the node of its child object (offset fields only).
    Table(&'a Table, Vec<Option<usize>>),
    Str(&'a [u8]),
    /// A vector of scalars or structs: raw bytes, element size, alignment.
    Bytes(&'a [u8], usize, usize),
    /// A vector of strings or tables: element nodes in order.
    Offsets(Vec<usize>),
}

struct Node<'a> {
    kind: Kind<'a>,
    /// Where the node is created in `Source` order: a source position and a tie-break (0 for a recorded object; a new
    /// object right after a sibling at position p is (p, 1), (p, 2)...; just before a sibling whose subtree starts at
    /// p it is (p, -n)). `None` for a new object whose siblings are all new: its parent creates it.
    key: Option<(usize, i64)>,
    /// The highest source position in this node's subtree (0 if none): where its creation begins.
    subtree: usize,
}

struct Plan<'a> {
    schema: &'a Schema,
    nodes: Vec<Node<'a>>,
    recipes: Recipes<'a>,
}

impl<'a> Plan<'a> {
    fn push(&mut self, kind: Kind<'a>, rank: usize, children: &[usize]) -> usize {
        let subtree = children
            .iter()
            .map(|&c| self.nodes[c].subtree)
            .fold(rank, usize::max);
        self.nodes.push(Node {
            kind,
            key: (rank > 0).then_some((rank, 0)),
            subtree,
        });
        self.nodes.len() - 1
    }

    /// Gives new nodes among `siblings` (in creation order) a key next to their recorded neighbours.
    fn place(&mut self, siblings: &[usize]) {
        for k in 0..siblings.len() {
            if self.nodes[siblings[k]].key.is_some() {
                continue;
            }
            // Right after the previous sibling (recorded, or placed just now).
            if let Some(prev) = siblings[..k].iter().rev().find_map(|&s| self.nodes[s].key) {
                self.nodes[siblings[k]].key = Some((prev.0, prev.1 + 1));
                continue;
            }
            // Before the next recorded sibling's subtree: the run of new nodes up to it gets -n..-1.
            if let Some(next) = siblings[k + 1..]
                .iter()
                .position(|&s| self.nodes[s].subtree > 0)
            {
                let start = self.nodes[siblings[k + 1 + next]].subtree;
                let run = next + 1;
                for (j, &s) in siblings[k..k + run].iter().enumerate() {
                    if self.nodes[s].key.is_none() {
                        self.nodes[s].key = Some((start, j as i64 - run as i64));
                    }
                }
            }
        }
    }

    fn add_table(&mut self, table: &'a Table, rank: usize) -> Result<usize> {
        let object = self.schema.object(table.object)?;
        if table.fields.len() != object.fields.len() {
            return Err(FormatError::invalid(format!(
                "{} has {} field slots, the schema {}",
                object.short_name(),
                table.fields.len(),
                object.fields.len()
            )));
        }
        let origin = table.origin.as_deref();
        let rank = origin.map_or(rank, |o| o.at);
        let mut children = vec![None; table.fields.len()];
        for (i, value) in table.fields.iter().enumerate() {
            let child_rank = origin.and_then(|o| o.child.get(i).copied()).unwrap_or(0);
            children[i] = match value {
                Some(Value::String(bytes)) => Some(self.push(Kind::Str(bytes), child_rank, &[])),
                Some(Value::Table(sub)) => Some(self.add_table(sub, child_rank)?),
                Some(Value::Vector(v)) => Some(self.add_vector(v, child_rank)?),
                _ => None,
            };
        }
        // New children of a recorded table go where the client's encoder creates them: in declared order among their
        // siblings.
        if rank > 0 {
            let order: Vec<usize> = self
                .fallback(table)?
                .iter()
                .filter_map(|&i| children[i])
                .collect();
            self.place(&order);
        }
        let ids: Vec<usize> = children.iter().flatten().copied().collect();
        Ok(self.push(Kind::Table(table, children), rank, &ids))
    }

    fn add_vector(&mut self, v: &'a Vector, rank: usize) -> Result<usize> {
        let (kind, ids) = match v {
            Vector::Scalars { base, bytes } => {
                (Kind::Bytes(bytes, base.size(), base.size()), Vec::new())
            }
            Vector::Structs { object, bytes } => {
                let sub = self.schema.object(*object)?;
                (Kind::Bytes(bytes, sub.bytesize, sub.minalign), Vec::new())
            }
            Vector::Strings { items, at } => {
                let mut ids = Vec::with_capacity(items.len());
                for (i, s) in items.iter().enumerate() {
                    let r = at.get(i).copied().unwrap_or(0);
                    ids.push(self.push(Kind::Str(s), r, &[]));
                }
                (Kind::Offsets(ids.clone()), ids)
            }
            Vector::Tables(items) => {
                let mut ids = Vec::with_capacity(items.len());
                for t in items {
                    ids.push(self.add_table(t, 0)?);
                }
                (Kind::Offsets(ids.clone()), ids)
            }
        };
        // New elements of a recorded vector: in order among the recorded ones.
        if rank > 0 {
            self.place(&ids);
        }
        Ok(self.push(kind, rank, &ids))
    }

    /// A table's fields in fallback order (declared or by name).
    fn fallback(&self, table: &Table) -> Result<&'a [usize]> {
        Ok(&self.schema.object(table.object)?.declared)
    }

    /// Fields in the order to add them: recorded fields by descending inline source position, each new field
    /// inserted right after the closest field declared before it (or first), as the client's builders add fields in
    /// declared order.
    fn field_sequence(&self, table: &Table) -> Result<Vec<usize>> {
        let fallback = self.fallback(table)?;
        let Some(origin) = table.origin.as_deref() else {
            return Ok(fallback.to_vec());
        };
        Ok(sequence(fallback, |i| {
            origin.inline.get(i).copied().unwrap_or(0)
        }))
    }
}

/// [`Plan::field_sequence`] of the fields `fallback` (in fallback order) whose inline source positions `inline` gives
/// (0: none). Every field before a new one is placed by the time it is, so the one closest before it is the one just
/// before it in `fallback`: each recorded field comes with the run of new fields after it in `fallback`, and a run at
/// the start of `fallback` comes first. Each field was inserted one by one, which took most of an encode.
fn sequence(fallback: &[usize], inline: impl Fn(usize) -> usize) -> Vec<usize> {
    let recorded = |i: usize| inline(i) > 0;
    let mut at: Vec<usize> = (0..fallback.len())
        .filter(|&k| recorded(fallback[k]))
        .collect();
    at.sort_by_key(|&k| std::cmp::Reverse(inline(fallback[k])));
    let run = |from: usize| (fallback[from..].iter().copied()).take_while(|&i| !recorded(i));
    let mut out = Vec::with_capacity(fallback.len());
    out.extend(run(0));
    for k in at {
        out.push(fallback[k]);
        out.extend(run(k + 1));
    }
    out
}

struct Emitter<'p, 'a> {
    plan: &'p Plan<'a>,
    builder: Builder,
    offsets: Vec<Option<Offset>>,
}

impl Emitter<'_, '_> {
    /// Writes node `id` (and, first, any child not written yet) and returns its offset.
    fn ensure(&mut self, id: usize) -> Result<Offset> {
        if let Some(off) = self.offsets[id] {
            return Ok(off);
        }
        let plan = self.plan;
        let offset = match &plan.nodes[id].kind {
            Kind::Str(bytes) => self.builder.create_string(bytes)?,
            Kind::Bytes(bytes, elem, align) => {
                self.builder.create_vector_bytes(bytes, *elem, *align)?
            }
            Kind::Offsets(items) => {
                let mut offs = Vec::with_capacity(items.len());
                for &item in items {
                    offs.push(self.ensure(item)?);
                }
                self.builder.create_vector_offsets(&offs)?
            }
            Kind::Table(table, children) => {
                let object = plan.schema.object(table.object)?;
                let recipe = plan
                    .recipes
                    .iter()
                    .find(|(name, _)| *name == object.short_name())
                    .map(|(_, r)| *r);
                for step in recipe.unwrap_or(&[]) {
                    let (Make::Elements(field) | Make::Child(field)) = *step;
                    let Some(child) = object.field_index(field).and_then(|i| children[i]) else {
                        continue;
                    };
                    match (step, &plan.nodes[child].kind) {
                        (Make::Elements(_), Kind::Offsets(items)) => {
                            for &item in items {
                                self.ensure(item)?;
                            }
                        }
                        _ => {
                            self.ensure(child)?;
                        }
                    }
                }
                let fallback = plan.fallback(table)?;
                for &i in fallback {
                    if let Some(child) = children[i] {
                        self.ensure(child)?;
                    }
                }
                self.write_table(table, children)?
            }
        };
        self.offsets[id] = Some(offset);
        Ok(offset)
    }

    fn write_table(&mut self, table: &Table, children: &[Option<usize>]) -> Result<Offset> {
        let plan = self.plan;
        let object = plan.schema.object(table.object)?;
        let sequence = plan.field_sequence(table)?;
        let start = self.builder.start_table()?;
        for &i in &sequence {
            let field = &object.fields[i];
            match &table.fields[i] {
                None => {}
                Some(Value::Scalar(s)) => {
                    self.builder.add_scalar(field.offset, &s.to_le_bytes())?
                }
                Some(Value::Struct(bytes)) => {
                    let sub = plan
                        .schema
                        .object(usize::try_from(field.ty.index).unwrap_or(usize::MAX))?;
                    if bytes.len() != sub.bytesize {
                        return Err(FormatError::invalid(format!(
                            "{}.{} holds {} bytes, the struct is {}",
                            object.short_name(),
                            field.name,
                            bytes.len(),
                            sub.bytesize
                        )));
                    }
                    self.builder.add_struct(field.offset, bytes, sub.minalign)?;
                }
                Some(_) => {
                    let child = children[i]
                        .and_then(|c| self.offsets[c])
                        .ok_or_else(|| FormatError::invalid("child written out of order"))?;
                    self.builder.add_offset(field.offset, child)?;
                }
            }
        }
        self.builder.end_table(start)
    }
}

#[cfg(test)]
mod tests {
    use super::sequence;

    /// The field sequence as it was made: each new field inserted one by one after the closest field before it.
    fn inserted(fallback: &[usize], inline: &dyn Fn(usize) -> usize) -> Vec<usize> {
        let mut out: Vec<usize> = fallback
            .iter()
            .copied()
            .filter(|&i| inline(i) > 0)
            .collect();
        out.sort_by_key(|&i| std::cmp::Reverse(inline(i)));
        for (k, &field) in fallback.iter().enumerate() {
            if inline(field) > 0 {
                continue;
            }
            let after = fallback[..k]
                .iter()
                .rev()
                .find_map(|p| out.iter().position(|o| o == p));
            match after {
                Some(pos) => out.insert(pos + 1, field),
                None => out.insert(0, field),
            }
        }
        out
    }

    /// Every order of recorded and new fields, ties among recorded positions too: the same sequence.
    #[test]
    fn the_sequence_is_the_one_inserting_each_field_made() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n) as usize
        };
        for _ in 0..2000 {
            let len = next(12);
            let mut fallback: Vec<usize> = (0..len).collect();
            for i in (1..len).rev() {
                fallback.swap(i, next(i as u64 + 1));
            }
            let positions: Vec<usize> = (0..len).map(|_| next(4) * 8).collect();
            let inline = |i: usize| positions[i];
            assert_eq!(
                sequence(&fallback, inline),
                inserted(&fallback, &inline),
                "{fallback:?} {positions:?}"
            );
        }
    }
}
