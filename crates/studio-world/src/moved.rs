//! What moved, appeared, went away or changed between two versions of a half, row by row and with where each stands,
//! so the map can draw it. A row is matched first whole, then by everything but where it stands (it moved), then by
//! where it stands (it changed); what is left appeared or went away.

use std::collections::HashMap;

use serde::Serialize;

use crate::rows::List;

/// The most items given for one half; the rest are counted.
const MOST: usize = 2_000;
/// The values that say where a row stands, past those whose last word is x, y or z.
const PLACE: [&str; 7] = ["x0", "y0", "z0", "x1", "y1", "z1", "points"];
/// Values ending in x, y or z that say something else: where a portal leads.
const NOT_PLACE: [&str; 2] = ["to ", "destination "];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    Moved,
    Appeared,
    Gone,
    Changed,
}

/// One row that is not as it was. `row`: its row now (before, for one gone); `from` and `to`: where it stood and
/// stands on the map (x, z), each none when the row has no place or was not there.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub list: String,
    pub label: String,
    pub row: Option<usize>,
    pub how: How,
    pub from: Option<[f32; 2]>,
    pub to: Option<[f32; 2]>,
}

type Row = [(String, String)];

fn is_place(name: &str) -> bool {
    if PLACE.contains(&name) {
        return true;
    }
    let last = name.rsplit(' ').next().unwrap_or(name);
    matches!(last, "x" | "y" | "z") && !NOT_PLACE.iter().any(|p| name.starts_with(p))
}

/// The row as text, only its place or only the rest.
fn key(row: &Row, place: bool) -> String {
    let mut out = String::new();
    for (n, v) in row.iter().filter(|(n, _)| is_place(n) == place) {
        out.push_str(n);
        out.push('=');
        out.push_str(v);
        out.push('\u{1f}');
    }
    out
}

fn number(row: &Row, name: &str) -> Option<f32> {
    let v = row.iter().find(|(n, _)| n == name)?.1.parse::<f32>().ok()?;
    v.is_finite().then_some(v)
}

/// Where a row stands on the map (x, z): its point, the middle of its corners, or its first point.
pub fn place_of(row: &Row) -> Option<[f32; 2]> {
    let pair = |x: &str, z: &str| Some([number(row, x)?, number(row, z)?]);
    let middle = |a: Option<[f32; 2]>, b: Option<[f32; 2]>| {
        Some([(a?[0] + b?[0]) / 2.0, (a?[1] + b?[1]) / 2.0])
    };
    if let Some(p) = pair("x", "z") {
        return Some(p);
    }
    if let Some(p) = middle(pair("x0", "z0"), pair("x1", "z1")) {
        return Some(p);
    }
    if let Some(p) = middle(
        pair("minimum x", "minimum z"),
        pair("maximum x", "maximum z"),
    ) {
        return Some(p);
    }
    for (x, z) in [
        ("position x", "position z"),
        ("placement position x", "placement position z"),
        ("center x", "center z"),
    ] {
        if let Some(p) = pair(x, z) {
            return Some(p);
        }
    }
    // A server NPC's points: "x y z; x y z".
    let first = row
        .iter()
        .find(|(n, _)| n == "points")?
        .1
        .split(';')
        .next()?;
    let v: Vec<f32> = first
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    (v.len() >= 3 && v[0].is_finite() && v[2].is_finite()).then(|| [v[0], v[2]])
}

/// Takes the first index kept under `key` that is not used yet.
fn take(by: &mut HashMap<String, Vec<usize>>, key: &str, used: &[bool]) -> Option<usize> {
    let list = by.get_mut(key)?;
    while let Some(i) = list.pop() {
        if !used[i] {
            return Some(i);
        }
    }
    None
}

fn index(rows: &[Vec<(String, String)>], place: Option<bool>) -> HashMap<String, Vec<usize>> {
    let mut by: HashMap<String, Vec<usize>> = HashMap::new();
    // Reversed, so `take` pops the first row first.
    for (i, row) in rows.iter().enumerate().rev() {
        let k = match place {
            None => format!("{}{}", key(row, false), key(row, true)),
            Some(p) => key(row, p),
        };
        by.entry(k).or_default().push(i);
    }
    by
}

/// What is not as it was in one list, in the order of its rows now, then those gone.
fn list_moved(before: &List, after: &List, out: &mut Vec<Moved>) {
    let (b, a) = (&before.rows, &after.rows);
    let mut used = vec![false; b.len()];
    // Each row now: the row before it is, and how it differs (none: the same).
    let mut found: Vec<Option<(usize, Option<How>)>> = vec![None; a.len()];
    // Whole, then all but the place, then the place alone.
    for (how, place) in [
        (None, None),
        (Some(How::Moved), Some(false)),
        (Some(How::Changed), Some(true)),
    ] {
        let mut by = index(b, place);
        for (i, row) in a.iter().enumerate() {
            if found[i].is_some() {
                continue;
            }
            let k = match place {
                None => format!("{}{}", key(row, false), key(row, true)),
                Some(p) => key(row, p),
            };
            // A row with no place is not matched by its place, nor one that is all place by the rest.
            if place.is_some() && k.is_empty() {
                continue;
            }
            if let Some(j) = take(&mut by, &k, &used) {
                used[j] = true;
                found[i] = Some((j, how));
            }
        }
    }
    // Rows with no place at all (the ground, a respawn area's boxes) cannot be told apart by where they stand: one
    // that is not as it was is the next such row before that nothing else took, changed, and not one that went away
    // and another that appeared.
    let placeless = |row: &Row| key(row, true).is_empty();
    let mut left = (0..b.len()).filter(|&j| !used[j] && placeless(&b[j]));
    for (i, row) in a.iter().enumerate() {
        if found[i].is_none()
            && placeless(row)
            && let Some(j) = left.next()
        {
            found[i] = Some((j, Some(How::Changed)));
        }
    }
    for f in found.iter().flatten() {
        used[f.0] = true;
    }
    let item = |row: Option<usize>, how: How, from: Option<[f32; 2]>, to: Option<[f32; 2]>| Moved {
        list: after.key.clone(),
        label: after.label.clone(),
        row,
        how,
        from,
        to,
    };
    for (i, f) in found.iter().enumerate() {
        match *f {
            Some((_, None)) => {}
            Some((j, Some(how))) => out.push(item(Some(i), how, place_of(&b[j]), place_of(&a[i]))),
            None => out.push(item(Some(i), How::Appeared, None, place_of(&a[i]))),
        }
    }
    for (j, _) in used.iter().enumerate().filter(|(_, u)| !**u) {
        out.push(Moved {
            list: before.key.clone(),
            label: before.label.clone(),
            ..item(Some(j), How::Gone, place_of(&b[j]), None)
        });
    }
}

/// What is not as it was from `before` to `after`, list by list; past [`MOST`] only counted.
pub fn moved(before: &[List], after: &[List]) -> (Vec<Moved>, usize) {
    let empty = |l: &List| List {
        key: l.key.clone(),
        label: l.label.clone(),
        rows: Vec::new(),
    };
    let mut out = Vec::new();
    for a in after {
        let b = before
            .iter()
            .find(|b| b.key == a.key)
            .cloned()
            .unwrap_or_else(|| empty(a));
        list_moved(&b, a, &mut out);
    }
    for b in before
        .iter()
        .filter(|b| after.iter().all(|a| a.key != b.key))
    {
        list_moved(b, &empty(b), &mut out);
    }
    let more = out.len().saturating_sub(MOST);
    out.truncate(MOST);
    (out, more)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn row(values: &[(&str, &str)]) -> Vec<(String, String)> {
        values
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn list(rows: Vec<Vec<(String, String)>>) -> Vec<List> {
        vec![List {
            key: "portals".to_owned(),
            label: "Portals".to_owned(),
            rows,
        }]
    }

    #[test]
    fn rows_are_matched_whole_then_by_what_they_are_then_by_place() {
        let gate = |x: &str, map: &str| row(&[("x", x), ("z", "5"), ("map", map), ("to x", "1")]);
        let before = list(vec![
            gate("1", "2"),
            gate("3", "4"),
            gate("9", "9"),
            gate("7", "7"),
        ]);
        // 1/2 stays, 3/4 moves to 6, 9/9 goes, 7/7 now leads to map 8, and 11/11 appears.
        let after = list(vec![
            gate("1", "2"),
            gate("6", "4"),
            gate("7", "8"),
            gate("11", "11"),
        ]);
        let (items, more) = moved(&before, &after);
        assert_eq!(more, 0);
        let hows: Vec<(Option<usize>, How)> = items.iter().map(|m| (m.row, m.how)).collect();
        assert_eq!(
            hows,
            [
                (Some(1), How::Moved),
                (Some(2), How::Changed),
                (Some(3), How::Appeared),
                (Some(2), How::Gone)
            ]
        );
        assert_eq!(items[0].from, Some([3.0, 5.0]));
        assert_eq!(items[0].to, Some([6.0, 5.0]));
        assert_eq!(items[3].from, Some([9.0, 5.0]));
        assert_eq!(items[3].to, None);
    }

    #[test]
    fn a_row_shifted_down_by_one_taken_out_above_it_is_not_moved() {
        let p = |x: &str| row(&[("x", x), ("z", "0")]);
        let (items, _) = moved(
            &list(vec![p("1"), p("2"), p("3")]),
            &list(vec![p("2"), p("3")]),
        );
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].how, How::Gone);
        assert_eq!(items[0].row, Some(0));
    }

    #[test]
    fn a_row_with_no_place_that_is_not_as_it_was_changed() {
        // The ground: one row of what its parts hash to, standing nowhere.
        let ground = |heights: &str| row(&[("extent", "1024"), ("heights", heights)]);
        let (items, _) = moved(&list(vec![ground("aa")]), &list(vec![ground("bb")]));
        let hows: Vec<_> = items.iter().map(|m| (m.row, m.how, m.to)).collect();
        assert_eq!(hows, [(Some(0), How::Changed, None)]);
        // One more now than before: the first is the one before, changed, and the other appeared.
        let (items, _) = moved(
            &list(vec![ground("aa")]),
            &list(vec![ground("bb"), ground("cc")]),
        );
        let hows: Vec<_> = items.iter().map(|m| (m.row, m.how)).collect();
        assert_eq!(hows, [(Some(0), How::Changed), (Some(1), How::Appeared)]);
    }

    #[test]
    fn rows_that_are_all_place_are_not_paired_as_moved() {
        // Walls: nothing but their corners, so all but the place is empty for every one.
        let wall = |x: &str| row(&[("x0", x), ("z0", "0"), ("x1", "9"), ("z1", "9")]);
        let (items, _) = moved(&list(vec![wall("1")]), &list(vec![wall("2")]));
        let hows: Vec<How> = items.iter().map(|m| m.how).collect();
        assert_eq!(hows, [How::Appeared, How::Gone]);
    }

    #[test]
    fn places_come_from_corners_boxes_positions_and_points() {
        assert_eq!(
            place_of(&row(&[("x0", "0"), ("z0", "2"), ("x1", "4"), ("z1", "6")])),
            Some([2.0, 4.0])
        );
        let b = row(&[
            ("minimum x", "0"),
            ("minimum z", "0"),
            ("maximum x", "2"),
            ("maximum z", "8"),
        ]);
        assert_eq!(place_of(&b), Some([1.0, 4.0]));
        assert_eq!(
            place_of(&row(&[
                ("placement position x", "3"),
                ("placement position z", "4")
            ])),
            Some([3.0, 4.0])
        );
        assert_eq!(
            place_of(&row(&[("points", "5 1 6; 7 1 8")])),
            Some([5.0, 6.0])
        );
        assert_eq!(place_of(&row(&[("size", "64")])), None);
        assert!(!is_place("to x"));
        assert!(!is_place("destination z"));
        assert!(is_place("placement forward y"));
    }
}
