#![allow(clippy::unwrap_used)]

use super::*;
use crate::commands::legacy_stage::tests::{Opened, list};
use crate::legacy::row_files::entry_now;

/// Each model's number, name and use count.
fn listed(c: &ModelChoices) -> Vec<(usize, &str, u32)> {
    c.models
        .iter()
        .map(|m| (m.model, m.name.as_str(), m.uses))
        .collect()
}

#[test]
fn an_old_clients_items_and_monsters_pick_from_the_clients_own_catalogs() {
    let o = Opened::new();
    let items = o.table(r"Item\Item.SData");
    let ask = |table, field, row| client_choices(&o.state, table, &list(field), row, &[]);

    // A sword: the client's Item\01.ITM, each entry by its mesh. The second sword's model 7 is past it.
    let sword = ask(items, "items", 0).unwrap();
    assert_eq!(
        (
            sword.catalog.as_str(),
            sword.archive_id,
            sword.list,
            sword.rows
        ),
        (r"Item\01.ITM", o.id, Some("entries"), "items")
    );
    assert_eq!(listed(&sword), [(0, "other.3DO", 0), (1, "sword.3DO", 1)]);
    let archive = o.state.archive(o.id).unwrap();
    assert_eq!(
        entry_now(&o.state, &archive, r"Item\01.ITM"),
        Some(sword.entry)
    );

    // Upper armour: the first body that may wear it, whose list it says it is.
    let upper = ask(items, "items", 2).unwrap();
    assert_eq!(upper.catalog, r"Character\Human\humf_upper.MLT");
    assert_eq!(listed(&upper), [(0, "up.3DC", 1)]);
    assert!(
        upper
            .note
            .as_deref()
            .unwrap()
            .contains("Every body has its own")
    );

    // A monster: the client's Monster.MON, every record named by its first part.
    let monsters = o.table(r"Monster\Monster.SData");
    let got = ask(monsters, "monsters", 1).unwrap();
    assert_eq!(
        (got.catalog.as_str(), got.rows),
        (r"Monster\Monster.MON", "monsters")
    );
    assert_eq!(
        listed(&got),
        [
            (0, "body.3DC", 1),
            (1, "body.3DC", 1),
            (2, "body.3DC", 0),
            (3, "body.3DC", 0)
        ]
    );
    // A row that is not there says so.
    assert!(ask(monsters, "monsters", 9).is_err());
}
