//! The profile registry: the built-in profiles are the code's own forms, a custom one stands on one of them, and
//! what cannot resolve is refused by name while the others still do.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use super::*;

fn custom(id: &str, inherits: &str, tables: &[(&str, &str)]) -> Custom {
    let pin = |(table, form): &(&str, &str)| ((*table).to_owned(), (*form).to_owned());
    Custom {
        registry: VERSION,
        id: id.to_owned(),
        name: format!("Server {id}"),
        inherits: inherits.to_owned(),
        tables: tables.iter().map(pin).collect(),
        notes: String::new(),
    }
}

fn forms<'a>(profile: &'a Profile, table: &str) -> Vec<&'a str> {
    let held = profile.tables.iter().find(|t| t.table == table);
    held.map_or_else(Vec::new, |t| t.forms.iter().map(|f| f.id).collect())
}

fn left_out(said: &[Diagnostic], id: &str) -> String {
    let found = said.iter().find(|d| d.profile == id);
    found.map_or_else(String::new, |d| d.text.clone())
}

#[test]
fn the_built_in_profiles_hold_the_forms_the_format_menu_has_for_their_episode() {
    let all = builtins();
    let ids: Vec<&str> = all.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6", "ep8"]);
    for profile in &all {
        assert!(profile.builtin && profile.inherits.is_none() && profile.base == profile.id);
        assert_eq!(profile.index_version, u32::from(profile.episode == 8));
        // Every form listed is a target of that table and of that episode, and none of them is left out.
        for table in &profile.tables {
            let kind = Kind::of_name(table.table).unwrap();
            let own: Vec<&str> = (episode::targets(kind).iter())
                .filter(|t| {
                    EPISODES
                        .iter()
                        .any(|(e, n, _)| *e == t.episode && *n == profile.episode)
                })
                .map(|t| t.id)
                .collect();
            let listed: Vec<&str> = table.forms.iter().map(|f| f.id).collect();
            assert_eq!(listed, own, "{} of {}", table.table, profile.id);
            assert!(!table.pinned);
        }
    }
    // Episode 6 keeps both item forms apart, and the one read from shStudio alone says it is not proven.
    let ep6 = &all[2];
    assert_eq!(forms(ep6, "Item.SData"), ["ep6-132", "ep6"]);
    let item = ep6.tables.iter().find(|t| t.table == "Item.SData").unwrap();
    assert!(item.forms[0].note.is_some() && item.forms[1].note.is_none());
    // Episode 4's item file is plain and Episode 5's is in the envelope, though both are 81 bytes a record.
    let sealed = |p: &Profile| {
        p.tables
            .iter()
            .find(|t| t.table == "Item.SData")
            .unwrap()
            .forms[0]
            .sealed
    };
    assert!(!sealed(&all[0]) && sealed(&all[1]));
}

#[test]
fn a_custom_profile_takes_its_episodes_forms_and_pins_the_ones_it_names() {
    let mine = custom(
        "my-server",
        "ep5",
        &[("Item.SData", "ep6"), ("Skill.SData", "ep6")],
    );
    let (all, said) = resolve(std::slice::from_ref(&mine));
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(all.len(), 5, "the four built-in ones, then it");
    let got = &all[4];
    assert_eq!(
        (got.id.as_str(), got.base, got.episode, got.index_version),
        ("my-server", "ep5", 5, 0)
    );
    assert_eq!(got.inherits.as_deref(), Some("ep5"));
    assert_eq!(
        forms(got, "Item.SData"),
        ["ep6"],
        "the one form it names, of another episode"
    );
    let item = got.tables.iter().find(|t| t.table == "Item.SData").unwrap();
    assert!(item.pinned);
    // What it does not name is Episode 5's, as the built-in profile has it.
    let ep5 = &all[1];
    assert_eq!(forms(got, "Monster.SData"), forms(ep5, "Monster.SData"));
    let monster = got
        .tables
        .iter()
        .find(|t| t.table == "Monster.SData")
        .unwrap();
    assert!(!monster.pinned);
}

#[test]
fn a_profile_on_another_custom_one_gets_both_pins_and_its_own_wins() {
    let base = custom(
        "base",
        "ep6",
        &[("Item.SData", "ep6-132"), ("Monster.SData", "ep8")],
    );
    let child = custom("child", "base", &[("Item.SData", "ep6")]);
    // Their order in the folder does not matter.
    let (all, said) = resolve(&[child, base]);
    assert!(said.is_empty(), "{said:?}");
    let got = all.iter().find(|p| p.id == "child").unwrap();
    assert_eq!(got.base, "ep6");
    assert_eq!(
        forms(got, "Item.SData"),
        ["ep6"],
        "its own pin over the one it stands on"
    );
    assert_eq!(
        forms(got, "Monster.SData"),
        ["ep8"],
        "the pin of the one it stands on"
    );
}

#[test]
fn what_cannot_resolve_is_refused_by_name_and_the_others_still_resolve() {
    let good = custom("good", "ep4", &[]);
    let a = custom("a", "b", &[]);
    let b = custom("b", "a", &[]);
    let orphan = custom("orphan", "nobody", &[]);
    let wrong_form = custom("wrong-form", "ep6", &[("Item.SData", "ep9")]);
    let wrong_table = custom("wrong-table", "ep6", &[("Nothing.SData", "ep6")]);
    let on_refused = custom("on-refused", "wrong-form", &[]);
    let mut newer = custom("newer", "ep6", &[]);
    newer.registry = VERSION + 1;
    let shadow = custom("ep6", "ep5", &[]);
    let shouting = custom("My Server", "ep6", &[]);
    let twin = custom("good", "ep5", &[]);
    let device = custom("nul", "ep6", &[]);
    let customs = [
        good,
        a,
        b,
        orphan,
        wrong_form,
        wrong_table,
        on_refused,
        newer,
        shadow,
        shouting,
        twin,
        device,
    ];
    let (all, said) = resolve(&customs);
    let ids: Vec<&str> = all
        .iter()
        .filter(|p| !p.builtin)
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(
        ids,
        ["good"],
        "only the first good one; its twin is refused"
    );
    assert!(
        left_out(&said, "a").contains("stands on itself: a -> b -> a"),
        "{said:?}"
    );
    assert!(left_out(&said, "b").contains("stands on itself"));
    assert!(left_out(&said, "orphan").contains("\"nobody\", which is no profile here"));
    let form = left_out(&said, "wrong-form");
    assert!(
        form.contains("Item.SData has no form \"ep9\"") && form.contains("ep6-132"),
        "{form}"
    );
    assert!(left_out(&said, "wrong-table").contains("Nothing.SData is no table"));
    assert!(left_out(&said, "on-refused").contains("which is itself refused"));
    assert!(left_out(&said, "newer").contains("registry version 2"));
    assert!(left_out(&said, "ep6").contains("built-in profile's"));
    assert!(left_out(&said, "My Server").contains("lower-case letters"));
    let twin = said
        .iter()
        .filter(|d| d.profile == "good")
        .map(|d| d.text.as_str());
    assert_eq!(
        twin.collect::<Vec<_>>(),
        ["left out: another profile here has its id"]
    );
    assert!(left_out(&said, "nul").contains("Windows keeps for a device"));
    assert_eq!(said.len(), 11, "each refused profile is said once");
}

#[test]
fn a_chain_longer_than_the_limit_is_refused_and_a_folder_of_too_many_says_so() {
    let mut customs = vec![custom("p0", "ep6", &[])];
    for n in 1..=DEPTH + 1 {
        customs.push(custom(&format!("p{n}"), &format!("p{}", n - 1), &[]));
    }
    let (all, said) = resolve(&customs);
    let deepest = format!("p{}", DEPTH + 1);
    assert!(
        all.iter().any(|p| p.id == format!("p{DEPTH}")),
        "through {DEPTH} others is allowed"
    );
    assert!(
        left_out(&said, &deepest).contains("more than 8 profiles"),
        "{said:?}"
    );

    let many: Vec<Custom> = (0..=MOST)
        .map(|n| custom(&format!("s{n}"), "ep4", &[]))
        .collect();
    let (all, said) = resolve(&many);
    assert_eq!(all.iter().filter(|p| !p.builtin).count(), MOST);
    assert!(left_out(&said, &format!("s{MOST}")).contains("more than 64 custom profiles"));
}

#[test]
fn a_file_with_a_key_the_registry_does_not_know_is_refused_whole() {
    let good = r#"{ "registry": 1, "id": "x", "name": "X", "inherits": "ep6", "tables": { "Item.SData": "ep6" } }"#;
    let read: Custom = serde_json::from_str(good).unwrap();
    assert_eq!(
        read.tables,
        BTreeMap::from([("Item.SData".to_owned(), "ep6".to_owned())])
    );
    assert_eq!(read.notes, "");
    // A misspelt key, a key that would carry a secret or a script: none is read past.
    for extra in [
        "\"inherit\": \"ep5\"",
        "\"key\": \"00ff\"",
        "\"script\": \"run()\"",
    ] {
        let text = good.replacen("\"registry\": 1", &format!("\"registry\": 1, {extra}"), 1);
        let refused = serde_json::from_str::<Custom>(&text)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("unknown field"), "{refused}");
    }
    assert!(
        serde_json::from_str::<Custom>(r#"{ "registry": 1, "id": "x", "name": "X" }"#).is_err()
    );
}

#[test]
fn a_table_is_checked_against_the_forms_its_profile_expects() {
    let (all, _) = resolve(&[custom("mine", "ep5", &[("Item.SData", "ep6")])]);
    let (ep5, mine) = (&all[1], &all[4]);
    // An 81-byte item file is Episode 4's and 5's form.
    assert!(expected(ep5, Kind::Item, &["ep4", "ep5"]).is_none());
    let other = expected(ep5, Kind::Item, &["ep6", "ep8"]).unwrap();
    assert_eq!(other.forms[0].id, "ep5");
    // The custom profile expects the 134 bytes it names.
    assert!(expected(mine, Kind::Item, &["ep6", "ep8"]).is_none());
    assert!(expected(mine, Kind::Item, &["ep4", "ep5"]).is_some_and(|t| t.pinned));
    // A table the profile says nothing of is not judged.
    let mut bare = mine.clone();
    bare.tables.clear();
    assert!(expected(&bare, Kind::Item, &["ep4"]).is_none());
}
