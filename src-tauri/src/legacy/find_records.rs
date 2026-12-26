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

use super::map_names::{Named, OwnNames, Standing, naming};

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
    /// A word of its name is what was typed but for a slip of the hand ([`near`]).
    Near,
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
    /// How the table of each kind found stands: whether a hit is of what is saved.
    pub standing: Vec<(Target, Standing)>,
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
    if lower.contains(query) || every_word() {
        return Some(By::Part);
    }
    near(&lower, query).then_some(By::Near)
}

/// The fewest letters a typed word has for a slip in it to be forgiven, and for two.
const ONE_SLIP_FROM: usize = 4;
const TWO_SLIPS_FROM: usize = 8;

/// The slips between `a` and `b`, at most `most`: a letter wrong, missing or added, or two next to each other
/// swapped. `None` for more.
fn slips(a: &[char], b: &[char], most: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    // Three rows of the table of distances: a swap looks two back.
    let mut before: Vec<usize> = vec![0; b.len() + 1];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let same = a[i - 1] == b[j - 1];
            row[j] = (last[j] + 1)
                .min(row[j - 1] + 1)
                .min(last[j - 1] + usize::from(!same));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        if row.iter().all(|d| *d > most) {
            return None;
        }
        before = last;
        last = row;
    }
    Some(last[b.len()]).filter(|d| *d <= most)
}

/// Whether `lower`, a name in lower case, is what `query` asks for but for a slip of the hand: every typed word is in
/// the name, or is a word of it (or the start of one) with one slip for 4 to 7 letters, two for 8 and more. A word of
/// three letters or fewer is taken as typed: one letter of it changed is another word. So is a number: one digit of
/// it changed is another number.
pub(crate) fn near(lower: &str, query: &str) -> bool {
    let words: Vec<Vec<char>> = (lower.split(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .map(|w| w.chars().collect())
        .collect();
    let mut slipped = false;
    let every = query.split(' ').all(|typed| {
        if lower.contains(typed) {
            return true;
        }
        let typed: Vec<char> = typed.chars().collect();
        if !typed.iter().any(|c| c.is_alphabetic()) {
            return false;
        }
        let most = match typed.len() {
            n if n >= TWO_SLIPS_FROM => 2,
            n if n >= ONE_SLIP_FROM => 1,
            _ => return false,
        };
        let is = |word: &Vec<char>| {
            // The whole word, or as much of it as was typed: a name is found before it is typed out.
            let start = &word[..word.len().min(typed.len())];
            slips(&typed, word, most).is_some() || slips(&typed, start, most).is_some()
        };
        slipped = true;
        words.iter().any(is)
    });
    every && slipped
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
    (read, exact): (bool, bool),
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
    let (mut hits, mut more) = search(&names, &kinds, keys, &text.to_lowercase(), MOST);
    if exact {
        // Asked for as it is written: the number, or the whole name. Nothing near it.
        let all = hits.len();
        hits.retain(|hit| matches!(hit.by, By::Key | By::Whole));
        more &= hits.len() == all;
    }
    let late = names.late();
    let mut found: Vec<Target> = hits.iter().map(|hit| hit.target).collect();
    found.dedup();
    let standing = (kinds.iter())
        .filter(|kind| found.contains(kind))
        .filter_map(|&kind| Some((kind, state.map_names.standing(state, id, kind)?)))
        .collect();
    let covered = |kind: &Target| late || names.covers(*kind);
    Ok(Records {
        hits,
        more,
        late,
        failed: names.failed(),
        missing: kinds.into_iter().filter(|k| !covered(k)).collect(),
        standing,
    })
}

/// The records of the open old client `id` that `keys` name (a kind and the key the client makes of its number) or
/// whose name holds `text`, among `kinds`. `read`: the names not read yet, or changed since, are read first, which
/// takes a second or two the first time; without it the search is of what is kept and [`Records::late`] says so.
/// `exact`: only a record whose number was asked for or whose whole name the text is.
#[tauri::command]
pub async fn legacy_find_records(
    app: AppHandle,
    id: u64,
    kinds: Vec<Target>,
    keys: Vec<(Target, u64)>,
    text: String,
    read: bool,
    exact: Option<bool>,
) -> CommandResult<Records> {
    crate::state::on_state(&app, move |state| {
        let how = (read, exact.unwrap_or(false));
        find_records(state, id, &kinds, &keys, &text, how)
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

    /// A slip of the hand still finds the name, after every name that holds what was typed: a letter wrong, missing,
    /// added or two swapped, one such for a word of 4 to 7 letters, two for 8 and more. A short word is taken as typed.
    #[test]
    fn a_slip_of_the_hand_still_finds_the_name_and_comes_last() {
        assert_eq!(
            by_name("Long Sword", "swrod"),
            Some(By::Near),
            "two swapped"
        );
        assert_eq!(by_name("Long Sword", "sward"), Some(By::Near), "one wrong");
        assert_eq!(by_name("Long Sword", "swrd"), Some(By::Near), "one missing");
        assert_eq!(by_name("Long Sword", "swoord"), Some(By::Near), "one added");
        assert_eq!(
            by_name("Long Sword", "lnog sword"),
            Some(By::Near),
            "one word of two"
        );
        assert_eq!(
            by_name("Swordfish Steak", "swrodf"),
            Some(By::Near),
            "the start of a word"
        );
        assert_eq!(
            by_name("Swordfish Steak", "swrodfihs"),
            Some(By::Near),
            "two for a long word"
        );
        assert_eq!(
            by_name("Silver Powder", "sliverr"),
            None,
            "two in seven letters"
        );
        assert_eq!(
            by_name("Silver Powder", "slivr"),
            None,
            "two slips in five letters"
        );
        assert_eq!(
            by_name("Wolf", "wof"),
            None,
            "three letters are taken as typed"
        );
        assert_eq!(by_name("Heal", "seal"), Some(By::Near));
        assert_eq!(
            by_name("Long Sword", "sward axe"),
            None,
            "every word must answer"
        );
        assert_eq!(
            by_name("Épée longue", "épéa"),
            Some(By::Near),
            "not ASCII only"
        );
        let item = [Target::Item];
        assert_eq!(
            found(&item, &[], "swrod"),
            [
                (Target::Item, 259, By::Near),
                (Target::Item, 257, By::Near),
                (Target::Item, 260, By::Near),
                (Target::Item, 258, By::Near),
            ],
            "the shorter name first, as for every reason"
        );
        // What holds the text as typed comes before what is only near it.
        let both = found(&[Target::Monster, Target::PlayerSkill], &[], "heal");
        assert_eq!(both, [(Target::PlayerSkill, 5, By::Whole)]);
        let near = found(&[Target::Monster, Target::PlayerSkill], &[], "wolg");
        assert_eq!(
            near,
            [
                (Target::Monster, 257, By::Near),
                (Target::Monster, 300, By::Near)
            ],
            "Werewolf holds no word that starts so"
        );
    }

    #[test]
    fn a_number_is_taken_as_typed() {
        assert!(
            near("[1000]etin", "1000 etni"),
            "the word slipped, the number is as typed"
        );
        assert!(!near("[1000]etin", "1005 etni"), "the number is in no name");
        assert!(!near("[1000]etin", "1005"));
        assert!(!near("100 pieces of noah's report", "1005"));
        assert!(near("long sword", "swrod"));
    }

    #[test]
    fn slips_are_counted_up_to_the_most_and_no_further() {
        let c = |s: &str| s.chars().collect::<Vec<_>>();
        assert_eq!(slips(&c("sword"), &c("sword"), 1), Some(0));
        assert_eq!(slips(&c("swrod"), &c("sword"), 1), Some(1));
        assert_eq!(slips(&c("sowrd"), &c("sword"), 2), Some(1));
        assert_eq!(slips(&c("swd"), &c("sword"), 1), None);
        assert_eq!(slips(&c("swd"), &c("sword"), 2), Some(2));
        assert_eq!(slips(&c(""), &c("ab"), 2), Some(2));
        assert_eq!(slips(&c("abcdef"), &c("ghijkl"), 2), None);
    }

    #[test]
    fn more_than_the_most_says_so() {
        let (hits, more) = search(&names(), &[Target::Item], &[], "sword", 2);
        assert_eq!((hits.len(), more), (2, true));
        let (hits, more) = search(&names(), &[Target::Item], &[], "sword", 4);
        assert_eq!((hits.len(), more), (4, false));
    }
}
