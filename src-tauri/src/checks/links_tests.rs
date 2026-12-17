//! The check of links ([`super`]): a project's tables, the server's files and an old client's own tables.

use super::*;

/// The broken links as `table: path`, with the key and the name of their row.
fn found(check: &LinkCheck) -> Vec<(String, Option<&str>, Option<&str>)> {
    let step = |s: &Step| match s {
        Step::Index(i) => i.to_string(),
        Step::Field(f) => f.clone(),
    };
    let place = |b: &BrokenLink| {
        let path: Vec<String> = b.path.iter().map(step).collect();
        format!("{}: {}", check.tables[b.table].title, path.join("/"))
    };
    let links = check.broken.iter();
    links
        .map(|b| (place(b), b.key.as_deref(), b.name.as_deref()))
        .collect()
}

/// Episode 8 has two editions of `NpcQuest.SData`, each with quests of its own.
#[test]
fn a_tables_own_rows_come_before_those_of_another_edition_of_it() {
    let quest = |id: u64| HashMap::from([(id, "x".to_owned())]);
    let all = HashMap::from([
        (
            Target::Quest,
            quest(1).into_iter().chain(quest(2)).collect(),
        ),
        (Target::Item, quest(7)),
    ]);
    let names = ClientNames {
        own: HashMap::from([(Target::Quest, quest(2))]),
        all: Arc::new(all),
    };
    let found = |target, key| names.label(target, key).is_some();
    assert!(found(Target::Quest, 2) && found(Target::Item, 7));
    assert!(!found(Target::Quest, 1) && !found(Target::Item, 8));
    assert!(names.covers(Target::Item) && !names.covers(Target::Monster));
}

/// The plan's first step of B12: the rules work on the old clients' own tables. What they find is printed. Needs
/// `STUDIO_LEGACY_SAMPLES`.
#[test]
fn old_clients_links_are_found_in_their_own_tables() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from) else {
        let required = std::env::var("STUDIO_REQUIRE_REAL_DATA").is_ok_and(|v| v == "1");
        assert!(!required, "STUDIO_LEGACY_SAMPLES is not set");
        return;
    };
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let work = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(work.path().to_owned());
        let sah = samples.join(client).join("data.sah");
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        let cancel = AtomicBool::new(false);
        let check = check_client(&state, id, &cancel, &mut |_, _| {});
        let check = check.unwrap().unwrap();
        let mut kinds: HashMap<String, usize> = HashMap::new();
        for b in &check.broken {
            let field = b.path.iter().rev().find_map(|s| match s {
                Step::Field(f) => Some(f.as_str()),
                Step::Index(_) => None,
            });
            let table = &check.tables[b.table].title;
            let kind = format!("{table} {}", field.unwrap());
            *kinds.entry(kind).or_default() += 1;
        }
        eprintln!(
            "{client}: {}; {kinds:#?}; not checked {:?}; unread {:?}; first {:?}",
            summary(&check),
            check.not_checked,
            check.unread,
            found(&check).into_iter().take(12).collect::<Vec<_>>()
        );
        assert!(check.checked > 1000, "{client}");
    }
}
