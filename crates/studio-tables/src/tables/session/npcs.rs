//! A new NPC of NPCQ `npcs`. NpcQuest.SData keeps its NPCs in 13 groups, one per kind, and finds an NPC by its group and
//! its place there (`npc_quest.rs` `from_doc` refuses a gap), so a
//! new NPC's key is (group << 16) | the place after the group's last NPC. Its record repeats both as its type and template
//! id, and has the group's shape: a gate keeper (group 2) has three destinations, any
//! other NPC none.

use super::{Result, Session, Step, refuse};
use crate::fb::{Table, Value, Vector};

/// Groups 1 to 13.
const GROUPS: std::ops::RangeInclusive<u64> = 1..=13;
const GATEKEEPER: u64 = 2;
const GATES: usize = 3;

/// `group`, when NpcQuest has it.
pub(super) fn known_group(group: u64) -> Result<u64> {
    if !GROUPS.contains(&group) {
        return Err(refuse(format!(
            "NPC kind {group} is none of NpcQuest's 13 groups (1 to 13)"
        )));
    }
    Ok(group)
}

impl Session {
    /// Whether `list` is NpcQuest's NPCs.
    pub(super) fn npc_list(&self, list: &[Step]) -> bool {
        self.rules.is_some_and(|r| r.schema_id == "NPCQ")
            && matches!(list, [Step::Field(f)] if f == "npcs")
    }

    /// Where a new NPC of `group` goes when no place is asked for: after the group's last NPC (after the groups before
    /// it when it has none).
    pub(super) fn npc_row(&self, list: &[Step], group: u64) -> Result<usize> {
        let keys = self.scalars_of(list, "key")?;
        Ok(keys
            .iter()
            .rposition(|k| k >> 16 <= group)
            .map_or(0, |i| i + 1))
    }

    /// Gives a new NPC row the type and template id of `key`, and its group's destinations: three for a gate keeper
    /// (copied ones kept, empty ones added), none for any other.
    pub(super) fn shape_npc(&self, t: &mut Table, key: u64) -> Result<()> {
        let group = key >> 16;
        self.set_table_scalar(t, "type", group)?;
        let object = self.schema().object(t.object)?;
        let id = match object.field_index("template_id") {
            Some(_) => "template_id",
            None => "id", // an NPC actor's
        };
        self.set_table_scalar(t, id, key & 0xFFFF)?;
        let Some(fi) = object.field_index("gates") else {
            return Ok(());
        };
        let gate =
            usize::try_from(object.fields[fi].ty.index).map_err(|_| refuse("no gate object"))?;
        let mut gates = match t.fields[fi].take() {
            Some(Value::Vector(Vector::Tables(rows))) => rows,
            _ => Vec::new(),
        };
        if group == GATEKEEPER {
            gates.truncate(GATES);
            while gates.len() < GATES {
                gates.push(self.empty_table(gate)?);
            }
        } else {
            gates.clear();
        }
        t.fields[fi] = Some(Value::Vector(Vector::Tables(gates)));
        Ok(())
    }
}
