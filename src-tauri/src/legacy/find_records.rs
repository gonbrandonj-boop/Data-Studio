//! Find's records of an open old client: its items, monsters, NPCs, quests, skills and item sets by number or by name,
//! whether or not their table is open in a tab.
//!
//! Nothing is read per keystroke. The names are the ones the client's own tables are named from, read once per table
//! and kept while what they were read from stands ([`KeptNames`](super::map_names::KeptNames)): an open table as it is
//! with its unsaved edits, else the change list's copy, else the archive's. A search looks through what is kept
//! ([`OwnNames::now`]) and says when that is late; the page then has the names read behind it (`read`) and asks again.
//! Nothing is kept on the disk.

use serde::Serialize;
use studio_formats::tables::labels::{LabelSource, Target, is_placeholder};
use tauri::AppHandle;

use crate::error::CommandResult;
use crate::state::AppState;

use super::map_names::{Named, OwnNames, naming};

/// Hits of one search of one client: Find shows fewer.
const MOST: usize = 60;

/// Why a record was found, the best reason first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum By {
    /// Its number was asked for.
    Key,
    /// Its name is the text.
    Whole,
    /// Its name starts with the text.
    Start,
    /// A word of its name starts with the text.
    Word,
    /// Its name holds the text, or every word of it.
    Part,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordHit {
    pub target: Target,
    pub key: u64,
    pub name: String,
    pub by: By,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Records {
    pub hits: Vec<RecordHit>,
    /// More records answer than `hits` holds.
    pub more: bool,
    /// A table's names are not read yet, or it changed since: the hits are of what was kept.
    pub late: bool,
    /// Why a table's names could not be read, when one could not.
    pub failed: Option<String>,
    /// The kinds asked for that no table of this client names.
    pub missing: Vec<Target>,
}

/// How `name` answers `query`, which is lower case with single spaces and not empty.
pub(crate) fn by_name(name: &str, query: &str) -> Option<By> {
    let lower = name.to_lowercase();
    if lower == query {
        return Some(By::Whole);
    }
    if lower.starts_with(query) {
        return Some(By::Start);
    }
    let starts_word = |at: usize| {
        lower[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
    };
    if lower.match_indices(query).any(|(at, _)| starts_word(at)) {
        return Some(By::Word);
    }
    let every_word = || query.split(' ').all(|word| lower.contains(word));
    (lower.contains(query) || every_word()).then_some(By::Part)
}

/// The names a search looks through: a client's kept names, or a test's.
pub(crate) trait Names {
    fn name(&self, target: Target, key: u64) -> Option<String>;
    fn each(&self, target: Target, with: &mut dyn FnMut(u64, &str));
}

impl Names for Named {
    fn name(&self, target: Target, key: u64) -> Option<String> {
        self.label(target, key).map(|label| label.name)
    }

    fn each(&self, target: Target, with: &mut dyn FnMut(u64, &str)) {
        for (key, name) in self.all(target) {
            with(key, name);
        }
    }
}

/// The records of `kinds` that `keys` name or whose name answers `text` (lower case, single spaces; empty: by number
/// only), at most `most`, and whether there are more. The best reason first, then the kinds in the order asked, the
/// shorter name, the name, the key: the same search gives the same list. A record asked for by its number is shown
/// whatever its name is; by name, one whose name was lost (`??`) is not.
pub(crate) fn search(
    names: &dyn Names,
    kinds: &[Target],
    keys: &[(Target, u64)],
    text: &str,
    most: usize,
) -> (Vec<RecordHit>, bool) {
    let order = |target: Target| kinds.iter().position(|k| *k == target);
    let mut found: Vec<(By, usize, RecordHit)> = Vec::new();
    for &(target, key) in keys {
        let (Some(at), Some(name)) = (order(target), names.name(target, key)) else {
            continue;
        };
        let by = By::Key;
        found.push((
            by,
            at,
            RecordHit {
                target,
                key,
                name,
                by,
            },
        ));
    }
    if !text.is_empty() {
        for (at, &target) in kinds.iter().enumerate() {
            names.each(target, &mut |key, name| {
                if is_placeholder(name) || keys.contains(&(target, key)) {
                    return;
                }
                if let Some(by) = by_name(name, text) {
                    let name = name.to_owned();
                    found.push((
                        by,
                        at,
                        RecordHit {
                            target,
                            key,
                            name,
                            by,
                        },
                    ));
                }
            });
        }
    }
    found.sort_by(|(by, at, a), (by_b, at_b, b)| {
        (by, at, a.name.len(), &a.name, a.key).cmp(&(by_b, at_b, b.name.len(), &b.name, b.key))
    });
    let more = found.len() > most;
    found.truncate(most);
    (found.into_iter().map(|(_, _, hit)| hit).collect(), more)
}

/// [`legacy_find_records`] on the app state.
pub(crate) fn find_records(
    state: &AppState,
    id: u64,
    kinds: &[Target],
    keys: &[(Target, u64)],
    text: &str,
    read: bool,
) -> CommandResult<Records> {
    state.archive(id)?;
    let kinds: Vec<Target> = (kinds.iter().copied())
        .filter(|kind| naming(*kind).is_some())
        .collect();
    let own = OwnNames::Client(id, kinds.clone());
    let names = if read {
        own.read(state)
    } else {
        own.now(state)
    };
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (hits, more) = search(&names, &kinds, keys, &text.to_lowercase(), MOST);
    let late = names.late();
    let covered = |kind: &Target| late || names.covers(*kind);
    Ok(Records {
        hits,
        more,
        late,
        failed: names.failed(),
        missing: kinds.into_iter().filter(|k| !covered(k)).collect(),
    })
}

/// The records of the open old client `id` that `keys` name (a kind and the key the client makes of its number) or
/// whose name holds `text`, among `kinds`. `read`: the names not read yet, or changed since, are read first, which
/// takes a second or two the first time; without it the search is of what is kept and [`Records::late`] says so.
#[tauri::command]
pub async fn legacy_find_records(
    app: AppHandle,
    id: u64,
    kinds: Vec<Target>,
    keys: Vec<(Target, u64)>,
    text: String,
    read: bool,
) -> CommandResult<Records> {
    crate::state::on_state(&app, move |state| {
        find_records(state, id, &kinds, &keys, &text, read)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    struct Fixed(HashMap<(Target, u64), &'static str>);

    impl Names for Fixed {
        fn name(&self, target: Target, key: u64) -> Option<String> {
            self.0.get(&(target, key)).map(|name| (*name).to_owned())
        }

        fn each(&self, target: Target, with: &mut dyn FnMut(u64, &str)) {
            for ((of, key), name) in &self.0 {
                if *of == target {
                    with(*key, name);
                }
            }
        }
    }

    fn names() -> Fixed {
        Fixed(HashMap::from([
            ((Target::Item, 257), "Long Sword"),
            ((Target::Item, 258), "Noble Long Sword"),
            ((Target::Item, 259), "Sword"),
            ((Target::Item, 260), "Swordfish Steak"),
            ((Target::Item, 261), "??"),
            ((Target::Item, 6443), "Silver Powder"),
            ((Target::Monster, 257), "Wolf"),
            ((Target::Monster, 300), "Grey Wolf"),
            ((Target::Monster, 301), "Werewolf"),
            ((Target::PlayerSkill, 5), "Heal"),
        ]))
    }

    fn found(kinds: &[Target], keys: &[(Target, u64)], text: &str) -> Vec<(Target, u64, By)> {
        let (hits, _) = search(&names(), kinds, keys, text, 60);
        hits.into_iter().map(|h| (h.target, h.key, h.by)).collect()
    }

    #[test]
    fn a_name_answers_whole_then_as_a_start_a_word_and_a_part() {
        assert_eq!(by_name("Sword", "sword"), Some(By::Whole));
        assert_eq!(by_name("Swordfish Steak", "sword"), Some(By::Start));
        assert_eq!(by_name("Noble Long Sword", "sword"), Some(By::Word));
        assert_eq!(by_name("Noble Long-Sword", "sword"), Some(By::Word));
        assert_eq!(by_name("Werewolf", "wolf"), Some(By::Part));
        assert_eq!(by_name("Noble Long Sword", "sword noble"), Some(By::Part));
        assert_eq!(by_name("Noble Long Sword", "sword axe"), None);
        assert_eq!(by_name("Épée", "épée"), Some(By::Whole), "not ASCII only");
    }

    #[test]
    fn the_best_reason_comes_first_and_the_order_is_the_same_each_time() {
        let item = [Target::Item];
        assert_eq!(
            found(&item, &[], "sword"),
            [
                (Target::Item, 259, By::Whole),
                (Target::Item, 260, By::Start),
                (Target::Item, 257, By::Word),
                (Target::Item, 258, By::Word),
            ]
        );
        let both = [Target::Item, Target::Monster];
        assert_eq!(
            found(&both, &[], "wolf"),
            [
                (Target::Monster, 257, By::Whole),
                (Target::Monster, 300, By::Word),
                (Target::Monster, 301, By::Part),
            ]
        );
    }

    #[test]
    fn a_number_finds_the_record_of_each_kind_that_has_it_and_only_among_the_kinds_asked() {
        let keys = [
            (Target::Item, 257),
            (Target::Monster, 257),
            (Target::Quest, 257),
        ];
        let all = [Target::Item, Target::Monster, Target::Quest];
        assert_eq!(
            found(&all, &keys, ""),
            [
                (Target::Item, 257, By::Key),
                (Target::Monster, 257, By::Key)
            ],
            "the same number once per kind, and no quest is made up"
        );
        assert_eq!(
            found(&[Target::Monster], &keys, ""),
            [(Target::Monster, 257, By::Key)]
        );
        // By its number a record shows whatever its name; by name a lost name does not, and no record shows twice.
        assert_eq!(
            found(&[Target::Item], &[(Target::Item, 261)], "??"),
            [(Target::Item, 261, By::Key)]
        );
        assert_eq!(
            found(&[Target::Item], &[(Target::Item, 259)], "sword")[..2],
            [(Target::Item, 259, By::Key), (Target::Item, 260, By::Start)]
        );
        assert!(found(&all, &[], "").is_empty(), "nothing asked");
    }

    #[test]
    fn more_than_the_most_says_so() {
        let (hits, more) = search(&names(), &[Target::Item], &[], "sword", 2);
        assert_eq!((hits.len(), more), (2, true));
        let (hits, more) = search(&names(), &[Target::Item], &[], "sword", 4);
        assert_eq!((hits.len(), more), (4, false));
    }
}
