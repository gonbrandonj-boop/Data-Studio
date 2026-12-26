//! The drop grades of an item table as bags of items: the game's, an old client's, or a file's. A grade is the
//! item's `record54`; a change is an ordinary edit of the table, which its own Save writes. What monsters drop is in
//! the server's database ([`crate::legacy::db::grades`]).

use serde::Serialize;
use tauri::AppHandle;

use super::tables::{TableState, with_doc, with_edit};
use crate::error::{CommandError, CommandResult};
use crate::legacy::db::grades::{Bag, bags_of, free_of, put_in};
use crate::state::AppState;
use crate::state::on_state;

#[derive(Debug, Serialize)]
pub struct ItemGrades {
    bags: Vec<Bag>,
    /// The grades the server's monsters drop; `None` while that is not known.
    dropped: Option<Vec<i64>>,
    /// The smallest grade that no item and no drop has.
    free: i64,
    /// What could not be read in the game folder.
    problems: Vec<String>,
}

#[tauri::command]
pub async fn item_grades(app: AppHandle, table_id: u64) -> CommandResult<ItemGrades> {
    on_state(&app, move |state| {
        may_edit(state, table_id)?;
        read(state, table_id)
    })
    .await
}

/// The client `archive_id`'s items by drop grade, from its own item table (with the changes staged for it): what a
/// monster's drop place shows beside its grade when no database is connected.
#[tauri::command]
pub async fn client_grade_bags(app: AppHandle, archive_id: u64) -> CommandResult<Vec<Bag>> {
    on_state(&app, move |state| client_bags(state, archive_id)).await
}

/// The item table files, in the order looked for: Episode 8's (whose clients keep an old Item.SData too, which the game
/// does not read), then the older episodes'.
const ITEM_TABLES: [&str; 2] = ["dbitemdata.sdata", "item.sdata"];

fn client_bags(state: &AppState, archive_id: u64) -> CommandResult<Vec<Bag>> {
    let archive = state.archive(archive_id)?;
    let pack = &archive.pack;
    let entry = ITEM_TABLES
        .iter()
        .find_map(|want| {
            (0..pack.entries().len()).find(|&i| {
                !pack.is_shadowed(i)
                    && pack
                        .display_name(i)
                        .rsplit('\\')
                        .next()
                        .is_some_and(|n| n.eq_ignore_ascii_case(want))
            })
        })
        .ok_or_else(|| CommandError::not_found("This client holds no item table"))?;
    // In the page the item table itself opens in, one chosen for it by hand first, as every reader of it.
    let (page, store) = (
        crate::legacy::route::page_of::reads_in(state, archive_id, entry),
        studio_formats::tables::legacy_layout::store()?,
    );
    let now = |at: usize| crate::legacy::route::bytes_now(state, archive_id, at);
    let (table, _) =
        crate::legacy::route::open_table(pack, entry, &now(entry)?, &store, page, &now)?;
    bags_of(&studio_formats::tables::Session::open(
        &table, &store, page,
    )?)
}

/// Refuses a table that cannot be edited.
fn may_edit(state: &AppState, table_id: u64) -> CommandResult<()> {
    with_doc(state, table_id, |doc| {
        if doc.older.is_some() || !doc.session.editable() {
            return Err(refuse(
                "This item table cannot be edited, so its drop grades cannot either",
            ));
        }
        Ok(())
    })
}

/// The grades of the table.
fn read(state: &AppState, table_id: u64) -> CommandResult<ItemGrades> {
    let bags = with_doc(state, table_id, |doc| bags_of(&doc.session))?;
    Ok(ItemGrades {
        free: free_of(&bags, std::iter::empty()),
        dropped: None,
        bags,
        problems: Vec::new(),
    })
}

/// Grade `grade` for `items`, each with the grade the window shows for it, one Undo step; 0 takes them out of their bag.
#[tauri::command]
pub async fn item_grades_set(
    app: AppHandle,
    table_id: u64,
    items: Vec<(String, i64)>,
    grade: String,
) -> CommandResult<TableState> {
    on_state(&app, move |state| {
        may_edit(state, table_id)?;
        put(state, table_id, &items, &grade)
    })
    .await
}

fn put(
    state: &AppState,
    table_id: u64,
    items: &[(String, i64)],
    grade: &str,
) -> CommandResult<TableState> {
    with_edit(state, table_id, |doc| {
        put_in(&mut doc.session, items, grade)
    })
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// An old client's table, with no server file and no database.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::commands::legacy_open::open;
    use crate::commands::tables::open_table;
    use crate::legacy::format_set_tests::item_sdata;
    use crate::legacy::route::tests::{client_of, entry, state};

    #[test]
    fn an_old_clients_items_go_into_a_bag_and_out_without_a_database() {
        let work = tempfile::tempdir().unwrap();
        let state = state(&work.path().join("profile"));
        let client = [("Item", vec![("Item.SData", item_sdata())])];
        let client = open(&state, &client_of(&work.path().join("client"), &client))
            .unwrap()
            .id;
        let items = open_table(&state, client, entry(&state, client, "Item\\Item.SData"));
        let id = tauri::async_runtime::block_on(items).unwrap().table_id;
        may_edit(&state, id).unwrap();
        let seen = || {
            let g = read(&state, id).unwrap();
            assert!(g.dropped.is_none() && g.problems.is_empty());
            let bags = g.bags.iter().map(|b| (b.grade, b.items[0].key.clone()));
            (bags.collect::<Vec<_>>(), g.free)
        };
        assert_eq!(seen(), (vec![], 1));
        let key = "1001".to_owned();
        put(&state, id, &[(key.clone(), 0)], "1").unwrap();
        assert_eq!(seen(), (vec![(1, key.clone())], 2));
        put(&state, id, &[(key.clone(), 1)], "0").unwrap();
        assert_eq!(seen(), (vec![], 1));
        with_doc(&state, id, |d| Ok(d.session.undo()?)).unwrap();
        assert_eq!(seen(), (vec![(1, key)], 2));

        with_doc(&state, id, |d| {
            d.older = Some("an older release".to_owned());
            Ok(())
        })
        .unwrap();
        assert!(may_edit(&state, id).is_err());
    }

    /// A monster's drop place names its grade's items from the client's own item table, with the changes staged for it;
    /// a client with no item table says so.
    #[test]
    fn a_clients_own_items_name_a_grade_with_no_database() {
        let work = tempfile::tempdir().unwrap();
        let state = state(&work.path().join("profile"));
        let client = [("Item", vec![("Item.SData", item_sdata())])];
        let client = open(&state, &client_of(&work.path().join("client"), &client))
            .unwrap()
            .id;
        assert!(client_bags(&state, client).unwrap().is_empty());
        let items = open_table(&state, client, entry(&state, client, "Item\\Item.SData"));
        let id = tauri::async_runtime::block_on(items).unwrap().table_id;
        put(&state, id, &[("1001".to_owned(), 0)], "7").unwrap();
        crate::legacy::changes_table::stage(&state, id)
            .unwrap()
            .unwrap();
        let bags = client_bags(&state, client).unwrap();
        assert_eq!(bags.len(), 1);
        assert_eq!((bags[0].grade, bags[0].items[0].key.as_str()), (7, "1001"));

        let other = [("Item", vec![("readme.txt", b"no items".to_vec())])];
        let other = open(&state, &client_of(&work.path().join("other"), &other))
            .unwrap()
            .id;
        let why = client_bags(&state, other).unwrap_err().to_string();
        assert!(why.contains("no item table"), "{why}");
    }

    /// A real client (`STUDIO_GRADE_CLIENT`, its data.sah, read only): the grades its items hold, with how many each.
    #[test]
    #[ignore = "needs a real client"]
    fn a_real_clients_grades_name_their_items() {
        let sah = std::path::PathBuf::from(std::env::var_os("STUDIO_GRADE_CLIENT").unwrap());
        let work = tempfile::tempdir().unwrap();
        let state = state(&work.path().join("profile"));
        let client = open(&state, &sah).unwrap().id;
        let bags = client_bags(&state, client).unwrap();
        assert!(!bags.is_empty());
        for grade in [7, 33, 207] {
            let bag = bags.iter().find(|b| b.grade == grade);
            let names: Vec<&str> = bag.map_or(Vec::new(), |b| {
                b.items.iter().take(3).map(|i| i.name.as_str()).collect()
            });
            println!(
                "grade {grade}: {} items, {names:?}",
                bag.map_or(0, |b| b.items.len())
            );
        }
    }

    /// Set STUDIO_EP8_ITEMS to an Episode 8 Item.SData (read only): grade 1 as shStudio shows it.
    #[test]
    fn the_grades_of_an_episode_8_file_are_shstudios() {
        let Some(path) = std::env::var_os("STUDIO_EP8_ITEMS") else {
            return;
        };
        let work = tempfile::tempdir().unwrap();
        let state = state(&work.path().join("profile"));
        let file =
            crate::commands::table_files::open_file(&state, std::path::Path::new(&path)).unwrap();
        may_edit(&state, file.table_id).unwrap();
        let bags = read(&state, file.table_id).unwrap().bags;
        let keys = |bag: &Bag| bag.items.iter().map(|i| i.key.clone()).collect::<Vec<_>>();
        eprintln!("{} grades, 1 to {}", bags.len(), bags[bags.len() - 1].grade);
        assert_eq!(
            (bags[0].grade, keys(&bags[0])),
            (1, ["25001", "25007", "25013"].map(String::from).to_vec())
        );
        assert_eq!(keys(&bags[1]), ["25002", "25008", "25014", "25044"]);
    }
}
