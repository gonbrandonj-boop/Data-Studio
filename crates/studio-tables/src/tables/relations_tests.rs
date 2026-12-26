//! `docs/DEPENDENCIES.md` is what the rules give ([`super`]): the file is written from them and held to them.

use std::fmt::Write as _;
use std::path::PathBuf;

use super::*;
use crate::sdata::episode::Episode;

const EPISODES: [(Episode, &str); 4] = [
    (Episode::Ep4, "4"),
    (Episode::Ep5, "5"),
    (Episode::Ep6, "6"),
    (Episode::Ep8, "8"),
];

fn noun(target: Target) -> &'static str {
    match target {
        Target::Item => "an item",
        Target::Monster => "a monster",
        Target::Npc => "an NPC",
        Target::Quest => "a quest",
        Target::PlayerSkill => "a player's skill",
        Target::NpcSkill => "a monster's skill",
        Target::Set => "a set",
        Target::Costume => "a costume",
        Target::Map => "a map",
        Target::Message => "a message",
        Target::MeshFile => "a mesh of the same file",
        Target::TextureFile => "a texture of the same file",
        Target::Action => "an action of the same file",
        Target::Grade => "a drop grade",
    }
}

/// What a table of `schema` is, in a few words.
fn table(schema: &str) -> &'static str {
    match schema {
        "ITEM" => "Items",
        "MONS" => "Monsters",
        "CASH" => "Mall products",
        "SETI" => "Sets",
        "SKIL" => "Skills",
        "NPCQ" => "NPCs and quests",
        "MONX" => "A server's monster file",
        "SIGL" => "Sigils (Episode 8)",
        "MLT_" => "A character's model list (.MLT)",
        "ITM_" => "An item model list (.ITM)",
        "ALT_" => "An action list (.ALT)",
        "vMAP" => "A server's map (.svmap)",
        other => panic!("{other} has reference rules and no name here"),
    }
}

fn followed(how: Followed) -> &'static str {
    match how {
        Followed::LookedUp => "looked up: found or missing",
        Followed::NamedOnly => "named only: no table lists the maps",
        Followed::ServerOnly => "the server's: not in a client",
        Followed::OwnFile => "inside its own file only",
    }
}

fn coverage(c: Coverage) -> &'static str {
    match c {
        Coverage::Supported => "supported",
        Coverage::Partial => "partial",
        Coverage::Unsupported => "unsupported",
        Coverage::Blocked => "blocked",
    }
}

fn why(why: GapWhy) -> &'static str {
    match why {
        GapWhy::NoRule => "no rule",
        GapWhy::Server => "the server's data",
        GapWhy::Text => "words in a text",
        GapWhy::Files => "files no reader names",
        GapWhy::Maps => "maps: listed under Maps, and no part of what a change reaches",
    }
}

fn render() -> String {
    let mut out = String::from(
        "# What refers to what\n\n\
         Written from the rules (`crates/studio-tables/src/tables/relations.rs`, test `relations_tests.rs`); do not\n\
         edit by hand. It says what the studio follows from one record to another, in which tables and episodes,\n\
         and what it does not follow. \"What uses this\" is a whole answer only where nothing of the second list and\n\
         no unread table stands in it: the window says so each time, and never shows \"none\" for what it did not\n\
         look at.\n\n\
         ## The references that are followed\n\n\
         An episode column says whether the studio has a form of that table for the episode; \"-\" is a file that is\n\
         no `.SData` table of an episode (a server's map, a model list). \"Held\" says that the made-up client of the tests holds a reference by\n\
         this rule, found and missing both, and that the index finds every one of them and nothing else\n\
         (`src-tauri/src/checks/graph_tests.rs`).\n\n\
         | Table | Where | Names | How it is followed | 4 | 5 | 6 | 8 | Held |\n\
         |---|---|---|---|---|---|---|---|---|\n",
    );
    for r in relations() {
        let fields = r.fields.join(" + ");
        let episodes = episodes_of(r.schema);
        let cells: Vec<&str> = (EPISODES.iter())
            .map(|(e, _)| match &episodes {
                Some(has) if has.contains(e) => "yes",
                Some(_) => "no form",
                None => "-",
            })
            .collect();
        let held = match HELD_TO_THE_FIXTURE.contains(&r.schema) {
            true => "yes",
            false => "no: outside a client's index",
        };
        let _ = writeln!(
            out,
            "| {} | `{}.{}` | {} | {} | {} | {held} |",
            table(r.schema),
            r.object,
            fields,
            noun(r.target),
            followed(r.followed),
            cells.join(" | "),
        );
    }
    out.push_str("\n## By the record that is named\n\n");
    let targets = [
        Target::Item,
        Target::Monster,
        Target::Npc,
        Target::Quest,
        Target::PlayerSkill,
        Target::NpcSkill,
        Target::Set,
        Target::Costume,
        Target::Map,
    ];
    for target in targets {
        let _ = writeln!(out, "### {}\n", noun(target));
        let named: Vec<String> = (relations().iter())
            .filter(|r| r.target == target)
            .map(|r| {
                format!(
                    "{} (`{}.{}`)",
                    table(r.schema),
                    r.object,
                    r.fields.join(" + ")
                )
            })
            .collect();
        match named.is_empty() {
            true => out.push_str("Named by: nothing the rules follow.\n\n"),
            false => {
                let _ = writeln!(out, "Named by: {}.\n", named.join("; "));
            }
        }
        let gaps = gaps_of(target);
        if gaps.is_empty() {
            out.push_str("Not followed: nothing is listed.\n\n");
            continue;
        }
        out.push_str("Not followed:\n\n");
        for gap in gaps {
            let _ = writeln!(out, "- {} ({}).", gap.what, why(gap.why));
        }
        out.push('\n');
    }
    out.push_str(
        "## Files, texts and maps\n\n\
         What a record leads to that is no row of a table. \"What uses this\" lists these under Files, Texts and\n\
         Maps, and a file's \"What names this file\" lists them the other way. A file is found as the game finds it,\n\
         by the name a row gives; nothing is linked because a number, a file name or a translated name happens\n\
         to match. The made-up clients of the tests hold each supported route with its edges and its non-edges\n\
         (`src-tauri/src/checks/files/uses_tests.rs`, `maps_tests.rs`, `graph_tests.rs`).\n\n\
         | From | To | Coverage | How |\n|---|---|---|---|\n",
    );
    for r in ROUTES {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} |",
            noun(r.about),
            r.what,
            coverage(r.coverage),
            r.note
        );
    }
    out.push_str(
        "\nA file a row names stands as one of: found; in the change list, not saved (the list adds it); found as\n\
         the file the game takes in its place; missing. A model stands as found, missing (its list was read and has\n\
         no such record) or not indexed (its list is not in the client or could not be read). A text stands as its\n\
         words, or as missing in a language whose file was read. A list is called whole only when every table was\n\
         read; a table that could not be read is named with why.\n\n\
         ## Coverage in numbers\n\n",
    );
    let count = |c: Coverage| ROUTES.iter().filter(|r| r.coverage == c).count();
    let unruled = |w: GapWhy| GAPS.iter().filter(|g| g.why == w).count();
    let looked = |f: Followed| relations().iter().filter(|r| r.followed == f).count();
    let _ = writeln!(
        out,
        "| Kind | Supported | Partial | Unsupported | Blocked |\n|---|---|---|---|---|\n\
         | References by number (the first list) | {} looked up | {} named only (maps), {} inside its own file | {} with no rule, {} inside a text | {} the server's |\n\
         | Files, texts and maps | {} | {} | {} | {} |\n",
        looked(Followed::LookedUp),
        looked(Followed::NamedOnly),
        looked(Followed::OwnFile),
        unruled(GapWhy::NoRule),
        unruled(GapWhy::Text),
        looked(Followed::ServerOnly) + unruled(GapWhy::Server),
        count(Coverage::Supported),
        count(Coverage::Partial),
        count(Coverage::Unsupported),
        count(Coverage::Blocked),
    );
    out.push_str(
        "Supported means: found by the game's own route, both ways, every state said, and all of the made-up\n\
         client's edges found with none added. It does not mean that the game was run: what the game does with a\n\
         reference is the owner's check (`docs/GAME_CHECKS.md`).\n\n",
    );
    out.push_str(
        "## How a reference stands\n\n\
         | Word | What it means |\n|---|---|\n\
         | found | a row of the client answers it |\n\
         | missing | the table it names was read and has no such row: the check of links lists it too |\n\
         | not indexed | the table it names is not in the client, or could not be read: nothing is known of the row |\n\
         | named only | a map: its number is named, and no table says which maps there are |\n\
         | not connected | a drop grade: only a server's items have one |\n\n\
         ## How far a change reaches\n\n\
         | Word | What it means |\n|---|---|\n\
         | breaks | it names the changed record itself: after the change the reference leads nowhere |\n\
         | follows | it names a record that breaks, or one that follows such a record |\n\n\
         What the game does with a reference that leads nowhere is not established here: the list says what the\n\
         tables hold, and the owner's checks in the game say what happens (`docs/GAME_CHECKS.md`).\n\n\
         ## What a repair writes\n\n\
         A repair points the references to one record at another record, or at nothing. It writes every reference\n\
         listed under \"The references that are followed\", with these limits:\n\n\
         - A field that says which row a row is (an item's own type and number, a sigil's number, the item a quest\n  \
         link is of) is never written: changing it is renumbering the row, not repairing a reference.\n\
         - An item's set is two bytes of the item's record, and a costume is the item's model: only those two bytes,\n  \
         or the model, are written. The rest of the record and the item's own number stay as they are.\n\
         - \"Nothing\" is written as zeros, and only where the studio reads zeros as no reference.\n\
         - A reference that names another record by the time of the write than when the change was shown is not\n  \
         written, and then no table of that repair is.\n\
         - What is listed as not followed is not repaired either: the studio does not know where it is.\n\n\
         A repair changes open tables only. Each table is saved by its own save, into its client's change list.\n",
    );
    out
}

fn file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/DEPENDENCIES.md")
}

/// The file in `docs` is the text above. With `STUDIO_FILL_DOCS` set, a file that differs is written again and the
/// test still fails, so a run that wrote is never taken for one that passed.
#[test]
fn the_dependency_document_is_what_the_rules_give() {
    let wanted = render();
    let have = std::fs::read_to_string(file()).unwrap_or_default();
    if have.replace("\r\n", "\n") == wanted {
        return;
    }
    if std::env::var_os("STUDIO_FILL_DOCS").is_some() {
        std::fs::write(file(), &wanted).unwrap();
        panic!("docs/DEPENDENCIES.md was written again from the rules: run the test once more");
    }
    panic!(
        "docs/DEPENDENCIES.md is not what the rules give: run this test with STUDIO_FILL_DOCS=1 to write it"
    );
}

#[test]
fn every_rule_says_how_far_it_is_followed_and_every_gap_is_about_a_record() {
    let all = relations();
    assert!(all.len() >= 24, "{}", all.len());
    for r in &all {
        assert!(!r.fields.is_empty(), "{}.{}", r.schema, r.object);
        let own = matches!(r.followed, Followed::OwnFile);
        assert_eq!(own, is_own_file(r.target), "{}.{}", r.schema, r.object);
        // Each has a name in the document.
        table(r.schema);
    }
    for gap in GAPS {
        assert!(!is_own_file(gap.about) && !gap.what.is_empty());
        assert!(!gap.what.ends_with('.'), "{}", gap.what);
    }
    // An item is what most rules name; a set is named by an item only.
    assert!(all.iter().filter(|r| r.target == Target::Item).count() >= 8);
    assert_eq!(all.iter().filter(|r| r.target == Target::Set).count(), 1);
    assert!(gaps_of(Target::Item).len() >= 3 && gaps_of(Target::MeshFile).is_empty());
}

#[test]
fn a_table_is_of_the_episodes_the_studio_has_a_form_of_it_for() {
    let quests = episodes_of("NPCQ").unwrap();
    assert!(quests.contains(&Episode::Ep4) && quests.contains(&Episode::Ep8));
    // A server's map and a model list are no `.SData` of the four.
    assert!(episodes_of("vMAP").is_none() && episodes_of("MLT_").is_none());
}
