//! What becomes of each field of a record when a table changes between two record forms: copied at its place, moved,
//! written into a column, filled in, cut short or not kept, with the rows it is so in.
//!
//! Nothing here reads a file. It is made of the places the change itself is made of (each form's bytes at their places
//! in the widest record, `Shape::wide` of `episode_item.rs` and `episode_skill.rs`) and of the change's own list of what
//! is not kept ([`Lost`]), so a count here is that list's count and the two cannot disagree.

use super::episode::Lost;

/// What becomes of a field, the worst first (the order the review lists them in).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fate {
    /// The target has no place for it: a row's value there is not kept.
    Dropped,
    /// The target holds fewer of its bytes: a value that needs the others is not kept.
    Cut,
    /// The source has none: the target's is the value the change's "Filled in" list says.
    Filled,
    /// One side is Episode 8's column files: the value is the column's of the same field, not bytes at a place.
    Mapped,
    /// The same bytes at another place of the record.
    Moved,
    /// The same bytes at the same place.
    Copied,
}

/// One field of the record in a change of format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fared {
    /// The field as the table names it, else the game's column with its bytes, as [`Lost::what`] names it.
    pub what: String,
    pub fate: Fate,
    /// What a row is (`item`, `skill level`), as [`Lost::unit`].
    pub unit: &'static str,
    /// The rows of the table: each has the field.
    pub rows: usize,
    /// The rows whose value is not kept, as the "Not kept" list counts them; 0 where every row's is.
    pub changed: usize,
}

/// The two forms of a record: for each byte of a record, its place in the widest (`None`: no known place there).
pub(super) struct Forms<'a> {
    pub from: &'a [Option<usize>],
    pub to: &'a [Option<usize>],
    /// One of the two is Episode 8's column files.
    pub columns: bool,
}

/// A byte of a field: where it is in a record of the source and of the target.
type Pair = (Option<usize>, Option<usize>);

/// Every field either form has, in the widest record's order (`width` bytes, byte `at` named by `named`), with what
/// becomes of it in the `rows` rows of the table. `lost`: the change's own list, whose counts are taken.
pub(super) fn fared(
    forms: &Forms<'_>,
    width: usize,
    named: impl Fn(usize) -> String,
    (rows, unit): (usize, &'static str),
    lost: &[Lost],
) -> Vec<Fared> {
    let at_of = |form: &[Option<usize>], place: usize| form.iter().position(|p| *p == Some(place));
    // A field's bytes: where each is in a record of the source and of the target.
    let mut fields: Vec<(String, Vec<Pair>)> = Vec::new();
    for place in 0..width {
        let pair = (at_of(forms.from, place), at_of(forms.to, place));
        if pair == (None, None) {
            continue;
        }
        let name = named(place);
        match fields.iter_mut().find(|(n, _)| *n == name) {
            Some((_, pairs)) => pairs.push(pair),
            None => fields.push((name, vec![pair])),
        }
    }
    let field = |(what, pairs): (String, Vec<Pair>)| {
        let held = pairs.iter().filter(|(from, _)| from.is_some()).count();
        let kept = pairs
            .iter()
            .filter(|(from, to)| from.is_some() && to.is_some());
        let fate = match kept.count() {
            _ if held == 0 => Fate::Filled,
            0 => Fate::Dropped,
            kept if kept < held => Fate::Cut,
            _ if forms.columns => Fate::Mapped,
            // The bytes the target adds to a field (a wider one) are not the source's to move.
            _ if pairs.iter().all(|(from, to)| from.is_none() || from == to) => Fate::Copied,
            _ => Fate::Moved,
        };
        let changed = lost.iter().filter(|l| l.what == what).map(|l| l.count);
        Fared {
            changed: changed.sum(),
            what,
            fate,
            unit,
            rows,
        }
    };
    fields.into_iter().map(field).collect()
}

/// `fields` of a change whose other side is Episode 8's column files: what was bytes at a place is a column's value.
pub(super) fn as_columns(fields: &mut [Fared]) {
    for f in fields {
        if matches!(f.fate, Fate::Copied | Fate::Moved) {
            f.fate = Fate::Mapped;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 6] = ["a", "a", "b", "c", "d", "e"];

    fn named(at: usize) -> String {
        NAMES[at].to_owned()
    }

    fn some(places: &[usize]) -> Vec<Option<usize>> {
        places.iter().map(|&p| Some(p)).collect()
    }

    fn fates(fields: &[Fared]) -> Vec<(&str, Fate, usize, usize)> {
        let mut out = Vec::new();
        for f in fields {
            out.push((f.what.as_str(), f.fate, f.rows, f.changed));
        }
        out
    }

    #[test]
    fn each_field_is_copied_moved_cut_dropped_or_filled_by_where_its_bytes_are() {
        // The source: a (2 bytes), b, c. The target: the low byte of a, then d, then c; b has no place, d is new.
        let (from, to) = (some(&[0, 1, 2, 3]), some(&[0, 4, 3]));
        let forms = Forms {
            from: &from,
            to: &to,
            columns: false,
        };
        let lost = [
            Lost::of("a", vec!["1:2".to_owned()]),
            Lost::of("b", vec!["1:1".to_owned(), "1:3".to_owned()]),
            Lost::of("rows after the last", Vec::new()),
        ];
        let fields = fared(&forms, 6, named, (3, "item"), &lost);
        assert_eq!(
            fates(&fields),
            [
                ("a", Fate::Cut, 3, 1),
                ("b", Fate::Dropped, 3, 2),
                ("c", Fate::Moved, 3, 0),
                ("d", Fate::Filled, 3, 0),
            ],
            "e is in neither form and is not listed"
        );
    }

    #[test]
    fn a_field_the_target_widens_is_copied_and_columns_are_mapped() {
        // The source holds one byte of a, the target both: nothing of the source's is cut.
        let (from, to) = (some(&[0, 2]), some(&[0, 1, 2]));
        let mut forms = Forms {
            from: &from,
            to: &to,
            columns: false,
        };
        let fields = fared(&forms, 6, named, (5, "item"), &[]);
        assert_eq!(
            fates(&fields),
            [("a", Fate::Copied, 5, 0), ("b", Fate::Moved, 5, 0)]
        );
        forms.columns = true;
        let mut columns = fared(&forms, 6, named, (5, "item"), &[]);
        assert!(columns.iter().all(|f| f.fate == Fate::Mapped));
        // The same for a change that was worked out as bytes and whose source was the column files.
        let mut bytes = fields;
        as_columns(&mut bytes);
        assert_eq!(bytes, columns);
        columns[0].fate = Fate::Dropped;
        as_columns(&mut columns);
        assert_eq!(
            columns[0].fate,
            Fate::Dropped,
            "only what is kept is a column's"
        );
    }

    #[test]
    fn a_byte_with_no_known_place_is_in_neither_list() {
        let (from, to) = (vec![Some(2), None, Some(3)], some(&[2, 3]));
        let forms = Forms {
            from: &from,
            to: &to,
            columns: false,
        };
        let fields = fared(&forms, 6, named, (1, "item"), &[]);
        assert_eq!(
            fates(&fields),
            [("b", Fate::Copied, 1, 0), ("c", Fate::Moved, 1, 0)]
        );
    }
}
