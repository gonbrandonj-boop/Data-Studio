//! The client's NPCs and quests beside the server's file ([`crate::server_quests`]).

use super::super::npc_quest::NpcQuestFile;
use super::more_tables;
use super::*;

/// With the maximum level the client reads a 60 as.
fn npc_quests() -> NpcQuestFile {
    let mut file = more_tables::npc_quests();
    file.quests[0].fixed[2] = 80;
    file
}

fn doc() -> TableDocument {
    let sealed = envelope::seal(&npc_quests().write()).unwrap();
    let made = convert(&[(Kind::NpcQuest, sealed)], &[], Some(LAYOUT)).unwrap();
    doc_of(&made, "npcq table")
}

/// Every field the client's table has is compared: one left out would be a difference nobody sees.
#[test]
fn every_field_has_a_column() {
    let doc = doc();
    let mut seen: Vec<(&str, Vec<&str>)> = Vec::new();
    for (object, key, own) in [
        ("Npc", "npc 1:1", ["key", "gates"].as_slice()),
        ("ItemQuestLink", "item 0:0", &["key"]),
        ("Quest", "quest 1", &["id"]),
        ("Gate", "npc 1:1", &[]),
        ("QuestResult", "quest 1", &[]),
    ] {
        let at = super::super::fields::object_of(&doc.schema, object);
        let fields = &doc.schema.object(at.unwrap()).unwrap().fields;
        let columns = crate::server_quests::columns(key);
        let within = match object {
            "Gate" => "gates.2.",
            "QuestResult" => "results.5.",
            _ => "",
        };
        let left = fields.iter().map(|f| f.name.as_str());
        let left = left.filter(|f| !own.contains(f));
        let left = left.filter(|f| !columns.iter().any(|c| c.server == format!("{within}{f}")));
        seen.push((object, left.collect()));
    }
    assert!(seen.iter().all(|s| s.1.is_empty()), "{seen:?}");
}
