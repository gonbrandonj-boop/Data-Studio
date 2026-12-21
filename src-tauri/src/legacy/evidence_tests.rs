//! What a client's tables say of its episode ([`super`]).

use super::*;

fn table(path: &str, episodes: &[u32]) -> TableSays {
    TableSays {
        path: path.to_owned(),
        form: String::new(),
        episodes: episodes.to_vec(),
        other_envelope: false,
    }
}

#[test]
fn the_tables_name_an_episode_only_when_all_of_them_fit_it() {
    let item5 = table(r"Data\Item\Item.SData", &[5]);
    let skill45 = table(r"Data\Character\Skill.SData", &[4, 5]);
    let monster = table(r"Data\Monster\Monster.SData", &[4, 5, 6]);
    let (fits, words) = conclude(false, &[item5.clone(), skill45.clone(), monster.clone()]);
    assert_eq!(fits, [5]);
    assert_eq!(words, "All 3 tables that tell fit Episode 5.");
    // Tables that fit several alike name none of them.
    let (fits, words) = conclude(false, &[skill45.clone(), monster.clone()]);
    assert_eq!(fits, [4, 5]);
    assert_eq!(
        words,
        "All 2 tables that tell fit Episode 4 or 5: nothing in them tells these apart."
    );
    let (fits, words) = conclude(false, std::slice::from_ref(&monster));
    assert_eq!(fits, [4, 5, 6]);
    assert_eq!(
        words,
        "The one table that tells fits Episode 4, 5 or 6: nothing in them tells these apart."
    );
    // An index that is not Episode 8's leaves Episode 8 out; one that is settles it.
    let item6 = table(r"Data\Item\Item.SData", &[6, 8]);
    let (fits, words) = conclude(false, std::slice::from_ref(&item6));
    assert_eq!(fits, [6]);
    assert_eq!(words, "The one table that tells fits Episode 6.");
    let both = [item6.clone(), table("KillStatus.SData", &[4, 5, 6, 8])];
    let (fits, words) = conclude(true, &both);
    assert_eq!(fits, [8]);
    assert_eq!(
        words,
        "The index says Episode 8, and all 2 tables that tell fit it."
    );
    let (fits, words) = conclude(true, &[]);
    assert_eq!(fits, [8]);
    assert!(words.starts_with("The index says Episode 8."), "{words}");
    // Tables of two episodes: none is chosen, and each is named.
    let (fits, words) = conclude(false, &[item6, skill45]);
    assert!(fits.is_empty());
    assert!(
        words.starts_with(
            "The tables fit no one episode: Item.SData is Episode 6 or 8's, Skill.SData is Episode 4 or 5's."
        ),
        "{words}"
    );
    // An index of one episode over tables of another is said, not settled.
    let (fits, words) = conclude(true, std::slice::from_ref(&item5));
    assert_eq!(fits, [5]);
    assert!(
        words.contains("fits Episode 5, and the index is Episode 8's"),
        "{words}"
    );
    let only8 = table("Item.SData", &[8]);
    let (fits, words) = conclude(false, std::slice::from_ref(&only8));
    assert_eq!(fits, [8]);
    assert!(words.contains("the index is not Episode 8's"), "{words}");
    let (fits, words) = conclude(false, &[]);
    assert!(fits.is_empty());
    assert_eq!(
        words,
        "No table of this client has a form that tells an episode."
    );
}

/// Each sample client's own tables, read only: what they say is printed, and it must hold the client's own episode.
/// Needs `STUDIO_LEGACY_SAMPLES`.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn each_sample_clients_tables_fit_its_own_episode() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for (client, episode) in [("EP4", 4), ("EP5", 5), ("EP6", 6), ("EP8", 8)] {
        let work = tempfile::tempdir().unwrap();
        let state = crate::legacy::route::tests::state(work.path());
        let sah = samples.join(client).join("data.sah");
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        let said = evidence(&state, id).unwrap();
        eprintln!("{client}: {said:#?}");
        // The samples are whole clients of one episode each: their tables must name exactly it.
        assert_eq!(said.fits, [episode], "{client}: {}", said.conclusion);
        assert!(said.silent.is_empty(), "{client}: {:?}", said.silent);
    }
}

/// An Episode 6 `Item.SData` (134 bytes a record) with one item, sealed as the client has it or plain.
fn item_file(sealed: bool) -> Vec<u8> {
    use studio_formats::sdata::item::{EP64_RECORD, ItemFile, ItemRecord};
    let mut fixed = vec![0u8; EP64_RECORD];
    (fixed[0], fixed[1], fixed[4]) = (1, 1, 5);
    let items = ItemFile {
        record: EP64_RECORD,
        groups: vec![vec![ItemRecord {
            texts: [b"Sword\0".to_vec(), Vec::new()],
            fixed,
        }]],
    };
    match sealed {
        true => envelope::seal(&items.write()).unwrap(),
        false => items.write(),
    }
}

#[test]
fn a_clients_item_table_is_read_as_it_is_and_its_envelope_is_part_of_what_it_says() {
    use crate::legacy::route::tests::{client_of, state};
    let said = |sealed: bool| {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let folders = [("Item", vec![("Item.SData", item_file(sealed))])];
        let sah = client_of(&dir.path().join("client"), &folders);
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        evidence(&state, id).unwrap()
    };
    // Sealed, as Episode 6's and Episode 8's clients hold it; the index (version 0) leaves Episode 8 out.
    let sealed = said(true);
    assert!(sealed.index.contains("version 0"), "{}", sealed.index);
    assert_eq!(sealed.tables.len(), 1, "{sealed:?}");
    let table = &sealed.tables[0];
    assert_eq!(table.path, r"Data\Item\Item.SData");
    assert_eq!(
        (table.episodes.as_slice(), table.other_envelope),
        ([6, 8].as_slice(), false)
    );
    assert!(table.form.contains("134 bytes a record"), "{}", table.form);
    assert_eq!(sealed.fits, [6]);
    assert_eq!(
        sealed.conclusion,
        "The one table that tells fits Episode 6."
    );
    // Plain: the same form, sealed as no client of that form has it. That is said, and the form still tells.
    let plain = said(false);
    assert!(plain.tables[0].other_envelope, "{plain:?}");
    assert_eq!(plain.fits, [6]);
    assert!(plain.silent.is_empty());
}
