//! The changes staged as one ([`Staged::with`]) stay one. A change that takes the
//! place of a change of a group joins it, so one Undo takes back the whole set (never the quests without their
//! texts); a lone change a grouped one takes the place of is in its copy, so the group's rows
//! name it before Undo takes it back too.

use studio_formats::sah::Sah;

use super::changes::{ChangeList, Staged, describe};

/// The new changes `unit` (each with the changes it took the place of) as one group: the group of the
/// first `with` (`first`, for changes staged as one) or of the earliest group they took a change of, which they join
/// with every change of those groups. A lone change a grouped one took the place of is named in its [`Staged::took`].
/// Answers whether one was, and whether a change staged alone joined a group (marked [`Staged::joined`]).
pub(super) fn join(
    list: &mut ChangeList,
    unit: &[&(u64, Vec<Staged>)],
    first: Option<u64>,
    index: &Sah,
) -> (bool, bool) {
    let joined: Vec<u64> = (unit.iter())
        .flat_map(|(_, d)| d)
        .filter_map(|s| s.with)
        .collect();
    let Some(group) = joined.iter().copied().min().or(first) else {
        return (false, false);
    };
    let alone = first.is_none() && !joined.is_empty();
    let mut absorbed = false;
    for &(n, dropped) in unit {
        let lone = (dropped.iter())
            .filter(|s| s.with.is_none())
            .map(|s| describe(index, &s.change).1);
        let lone: Vec<String> = lone.collect();
        absorbed |= !lone.is_empty();
        let took = (dropped.iter())
            .flat_map(|s| s.took.iter().cloned())
            .chain(lone);
        if let Some(s) = list.changes.iter_mut().find(|s| s.id == *n) {
            s.took.extend(took);
        }
    }
    let ids: Vec<u64> = unit.iter().map(|(n, _)| *n).collect();
    let member = |s: &Staged| ids.contains(&s.id) || s.with.is_some_and(|w| joined.contains(&w));
    for s in list.changes.iter_mut().filter(|s| member(s)) {
        s.with = Some(group);
        s.joined |= alone && ids.contains(&s.id);
    }
    (absorbed, alone)
}

/// The earlier changes the group `group` of `list` took the place of, which its Undo takes back too; and
/// the changes staged alone that joined it, which go with it too.
pub(super) fn also(list: &ChangeList, group: u64, index: &Sah) -> Option<String> {
    let members = || list.changes.iter().filter(|s| s.with == Some(group));
    let took: Vec<&str> = members()
        .flat_map(|s| s.took.iter().map(String::as_str))
        .collect();
    let joined: Vec<String> = (members().filter(|s| s.joined))
        .map(|s| describe(index, &s.change).1)
        .collect();
    let took = match took.as_slice() {
        [] => None,
        [one] => Some(format!(
            "the earlier change one of them took the place of: {one}"
        )),
        many => Some(format!(
            "the earlier changes they took the place of: {}",
            many.join("; ")
        )),
    };
    let joined = match joined.as_slice() {
        [] => None,
        [one] => Some(format!("the change saved alone that joined them: {one}")),
        many => Some(format!(
            "the changes saved alone that joined them: {}",
            many.join("; ")
        )),
    };
    let parts: Vec<String> = took.into_iter().chain(joined).collect();
    (!parts.is_empty()).then(|| parts.join(", and "))
}
