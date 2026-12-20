//! Each row's identity across a tab's edits. The tab's edits name a row by its place in its list at the moment they
//! are applied, and a row taken out moves every row after it up; an identity does not move: a row the file held when
//! the edits began is known by its place in that file, whatever was added or taken out around it since, and a row an
//! edit added by that edit. By it the tab shows, beside a row as the edits leave it, what the file holds for it.
//!
//! Every edit that adds rows adds them after its list's last (`world_write`), so the rows a list has more of after an
//! edit are its last ones. A list whose row count is not the one these rules give is no longer followed, rather than
//! followed wrongly: its rows are then shown without identities.

use std::collections::BTreeMap;

use studio_formats::legacy::world_write::{self as ww, Form};

use super::Op;

/// A row's identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Id {
    /// Row `0` of its list in the file the edits began on.
    Read(usize),
    /// The `nth` row added by the tab's edit `edit` (counted from 1, as the screen counts them).
    Added { edit: usize, nth: usize },
    /// The `0`th row laid by the tab's rules, which are laid after every other edit.
    Laid(usize),
}

impl Id {
    /// As the tab keeps it: `12`, `+3.0`, `~7`.
    pub(crate) fn text(self) -> String {
        match self {
            Id::Read(row) => row.to_string(),
            Id::Added { edit, nth } => format!("+{edit}.{nth}"),
            Id::Laid(nth) => format!("~{nth}"),
        }
    }
}

/// The identities of every list's rows; `None` for a list no longer followed.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ids {
    lists: BTreeMap<&'static str, Option<Vec<Id>>>,
}

/// The rows an edit takes out, by list, as [`Ids::taking`] finds them before it is applied.
pub(super) type Taken = Vec<(String, Vec<usize>)>;

/// The rows of `list` whose first word, the file they name, is `file`.
fn naming(bytes: &[u8], list: &ww::List, file: usize) -> Vec<usize> {
    let names = |&(_, &at): &(usize, &usize)| {
        (bytes.get(at..at + 4)).is_some_and(|w| w == (file as u32).to_le_bytes())
    };
    (list.rows.iter().enumerate())
        .filter(names)
        .map(|(row, _)| row)
        .collect()
}

impl Ids {
    /// The rows of the file the edits begin on; none when the file does not read.
    pub(super) fn read(form: Form, bytes: &[u8]) -> Self {
        let Ok(map) = ww::map(form, bytes) else {
            return Self::default();
        };
        let lists = (map.lists.iter())
            .map(|l| (l.key, Some((0..l.rows.len()).map(Id::Read).collect())))
            .collect();
        Self { lists }
    }

    /// The rows `op` takes out of `bytes`, the file just before it: a row by its place, a file with every row that
    /// names it (a building with its moving buildings, as `world_write::delete_file` takes them).
    pub(super) fn taking(form: Form, bytes: &[u8], op: &Op) -> Taken {
        match op {
            Op::RemoveRow { list, row, .. } => vec![(list.clone(), vec![*row])],
            Op::Delete { list, at, .. } => {
                let Ok(map) = ww::map(form, bytes) else {
                    return Vec::new();
                };
                let also = (list == "place0").then_some("mani");
                (std::iter::once(list.as_str()).chain(also))
                    .filter_map(|key| {
                        let l = map.list(key).ok()?;
                        Some((key.to_owned(), naming(bytes, l, *at)))
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// After edit `edit` was applied and left `bytes`: the rows it took out (`taken`) go, and each row a list has
    /// more of is one it added after the last. A list whose rows are then not as many as the file's is no longer
    /// followed.
    pub(super) fn after(&mut self, form: Form, bytes: &[u8], taken: Taken, edit: Option<usize>) {
        for (list, mut rows) in taken {
            let Some(Some(ids)) = self.lists.get_mut(list.as_str()) else {
                continue;
            };
            rows.sort_unstable();
            rows.dedup();
            for row in rows.into_iter().rev() {
                if row < ids.len() {
                    ids.remove(row);
                }
            }
        }
        let Ok(map) = ww::map(form, bytes) else {
            return;
        };
        for l in &map.lists {
            let ids = self.lists.entry(l.key).or_insert(None);
            let Some(known) = ids else { continue };
            let more = l.rows.len().saturating_sub(known.len());
            known.extend((0..more).map(|nth| match edit {
                Some(edit) => Id::Added { edit, nth },
                None => Id::Laid(nth),
            }));
            if known.len() != l.rows.len() {
                *ids = None;
            }
        }
    }

    /// The identity of each row of `list`, in the list's order now; `None` for a list no longer followed.
    pub(crate) fn of(&self, list: &str) -> Option<&[Id]> {
        self.lists.get(list)?.as_deref()
    }
}
