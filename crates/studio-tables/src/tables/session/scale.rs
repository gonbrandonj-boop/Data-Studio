//! Scale: several number columns of many rows multiplied by one percent, as one undo step, and what it would change
//! before it is made. Whole numbers are scaled in whole numbers (no f64), so what is shown is what is stored.

use serde::{Deserialize, Serialize};

use super::batch::BatchChange;
use super::draft::Restore;
use super::transfer::SAMPLE_ROWS;
use super::{Edit, Result, Session, Step, refuse};
use crate::fb::{BaseType, Scalar};
use crate::tables::cells::show_scalar;
use crate::tables::path::resolve;

/// The most columns one scale takes.
pub const MOST_COLUMNS: usize = 64;
/// The digits a percent has before its point, and after it.
const PERCENT_DIGITS: (usize, usize) = (6, 4);

/// How a whole-number column takes a result that is not whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rounding {
    /// A half goes away from 0.
    Nearest,
    Down,
    Up,
}

/// The rows a scale is narrowed to: those whose whole-number column `column` holds `from` to `to`, both counted.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Within {
    pub column: String,
    pub from: i64,
    pub to: i64,
}

/// What is scaled and how.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scale {
    pub columns: Vec<String>,
    /// "110" makes every value 10 % larger: digits, with up to 4 decimals.
    pub percent: String,
    pub rounding: Rounding,
    pub within: Option<Within>,
}

/// What a scale would change in one column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnScale {
    pub column: String,
    /// The values that get another one stored.
    pub changes: usize,
    /// Of those, the ones whose exact result was not a whole number.
    pub rounded: usize,
    /// The rows that have no such value (an item without that record), left as they are.
    pub without: usize,
    /// The first 20 of them, as the list shows them.
    pub sample: Vec<BatchChange>,
}

/// What a scale would change: of `rows`, `in_range` are in the range asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScalePreview {
    pub rows: usize,
    pub in_range: usize,
    pub changes: usize,
    pub columns: Vec<ColumnScale>,
}

/// One value a scale changes.
struct Scaled {
    row: usize,
    edit: Edit,
    old: String,
    new: String,
    rounded: bool,
}

/// A column's part of a scale.
struct Column {
    column: String,
    without: usize,
    changed: Vec<Scaled>,
}

/// A percent as a fraction: "112.5" is 1125 / 1000.
fn fraction(percent: &str) -> Result<(i128, i128)> {
    let text = percent.trim();
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let shaped = !whole.is_empty()
        && whole.len() <= PERCENT_DIGITS.0
        && part.len() <= PERCENT_DIGITS.1
        && digits(whole)
        && digits(part)
        && (part.is_empty() != text.contains('.'));
    let number = format!("{whole}{part}").parse::<i128>().ok();
    match number.filter(|_| shaped) {
        Some(0) => Err(refuse(
            "0 % would empty every value: set them with Batch edit (=0) if that is meant",
        )),
        Some(n) => Ok((n, 100 * 10_i128.pow(part.len() as u32))),
        None => Err(refuse(format!(
            "\"{text}\" is not a percent: digits, with up to 4 decimals (112.5)"
        ))),
    }
}

/// `value` times `num / den` as a whole number, and whether it had to be rounded. `None`: too large to count.
fn times(value: i128, (num, den): (i128, i128), rounding: Rounding) -> Option<(i128, bool)> {
    let exact = value.checked_mul(num)?;
    let whole = match rounding {
        Rounding::Down => exact.div_euclid(den),
        Rounding::Up => -(-exact).div_euclid(den),
        Rounding::Nearest => {
            let near = (exact.abs().checked_mul(2)?.checked_add(den)?) / (2 * den);
            if exact < 0 { -near } else { near }
        }
    };
    Some((whole, exact % den != 0))
}

/// A whole number of `s`, which a bool is not.
fn whole(s: Scalar) -> Option<i128> {
    match s.base {
        BaseType::Bool | BaseType::Float | BaseType::Double => None,
        BaseType::ULong => Some(i128::from(s.bits)),
        _ => s.as_i64().map(i128::from),
    }
}

/// The text of `s` scaled, and whether a whole number had to be rounded. `decimals`: those its column takes.
fn scaled_text(
    s: Scalar,
    by: (i128, i128),
    rounding: Rounding,
    decimals: Option<usize>,
) -> Result<(String, bool)> {
    if let Some(value) = whole(s) {
        let (next, rounded) = times(value, by, rounding)
            .ok_or_else(|| refuse("the result is too large for any column"))?;
        return Ok((next.to_string(), rounded));
    }
    let value = s
        .as_f64()
        .ok_or_else(|| refuse("only number columns are scaled"))?;
    let next = value * by.0 as f64 / by.1 as f64;
    Ok(match decimals {
        // A column of decimals that takes whole numbers only.
        Some(0) => {
            let whole = match rounding {
                Rounding::Down => next.floor(),
                Rounding::Up => next.ceil(),
                Rounding::Nearest => next.round(),
            };
            // Adding 0 makes a negative zero a plain one: "0", never "-0".
            (format!("{}", whole + 0.0), whole != next)
        }
        Some(most) => {
            let unit = 10_f64.powi(most as i32);
            (((next * unit).round() / unit).to_string(), false)
        }
        None => (format!("{next}"), false),
    })
}

impl Session {
    /// Multiplies the columns `scale` names by its percent in the given rows of the list at `list` (those in its
    /// range), as one undo step. Every value is checked before anything changes. How many values changed.
    pub fn scale(&mut self, list: &[Step], rows: &[usize], scale: &Scale) -> Result<usize> {
        let (_, columns) = self.scale_edits(list, rows, scale)?;
        let edits: Vec<Edit> = (columns.into_iter())
            .flat_map(|c| c.changed)
            .map(|c| c.edit)
            .collect();
        let count = edits.len();
        if count > 0 {
            self.commit(Edit::Group(edits))?;
        }
        Ok(count)
    }

    /// What [`Session::scale`] would write, and refuses what it would refuse: the edits are made and taken back, with no
    /// undo step and no new revision.
    pub fn scale_preview(
        &mut self,
        list: &[Step],
        rows: &[usize],
        scale: &Scale,
    ) -> Result<ScalePreview> {
        let (in_range, columns) = self.scale_edits(list, rows, scale)?;
        let mut told = Vec::with_capacity(columns.len());
        let mut edits = Vec::new();
        for c in columns {
            told.push(ColumnScale {
                column: c.column,
                changes: c.changed.len(),
                rounded: c.changed.iter().filter(|x| x.rounded).count(),
                without: c.without,
                sample: (c.changed.iter().take(SAMPLE_ROWS))
                    .map(|x| BatchChange {
                        row: x.row,
                        old: x.old.clone(),
                        new: x.new.clone(),
                    })
                    .collect(),
            });
            edits.extend(c.changed.into_iter().map(|x| x.edit));
        }
        let changes = edits.len();
        if changes > 0 {
            // As a commit checks them, on the document they would stand in.
            let edits = self.keep_numbers(Edit::Group(edits))?;
            self.keep_keys(&edits)?;
            self.apply(&edits)?;
            let draft = Restore {
                undo: edits.inverse(),
                session: self,
            };
            draft.session.refuse_new_gap(&edits)?;
        }
        Ok(ScalePreview {
            rows: rows.len(),
            in_range,
            changes,
            columns: told,
        })
    }

    /// The rows of `rows` that `within` keeps.
    /// Those of `rows` of the list at `list` that a scale with the range `within` would change: every one without a
    /// range. Changes nothing. A row the list does not have is refused.
    pub fn scale_rows(
        &self,
        list: &[Step],
        rows: &[usize],
        within: Option<&Within>,
    ) -> Result<Vec<usize>> {
        let kept = self.rows_within(list, rows, within)?;
        self.rows_there(list, &kept)?;
        Ok(kept)
    }

    /// Refuses a row the list does not have.
    fn rows_there(&self, list: &[Step], rows: &[usize]) -> Result<()> {
        for &r in rows {
            let row = [list, &[Step::Index(r)]].concat();
            resolve(self.schema(), &self.doc.root, &row)
                .map_err(|_| refuse(format!("row {r} is not in the list")))?;
        }
        Ok(())
    }

    fn rows_within(
        &self,
        list: &[Step],
        rows: &[usize],
        within: Option<&Within>,
    ) -> Result<Vec<usize>> {
        let Some(within) = within else {
            return Ok(rows.to_vec());
        };
        if within.from > within.to {
            return Err(refuse(format!(
                "{} to {} holds no row: the first number is the smaller one",
                within.from, within.to
            )));
        }
        let mut kept = Vec::new();
        for &r in rows {
            let path = cell_path(list, r, &within.column);
            let value = self.number_at(&path)?.0.and_then(whole).ok_or_else(|| {
                refuse(format!(
                    "{} of row {r} is not a whole number: the range needs a column of whole numbers",
                    within.column
                ))
            })?;
            if (i128::from(within.from)..=i128::from(within.to)).contains(&value) {
                kept.push(r);
            }
        }
        Ok(kept)
    }

    /// The edits of [`Session::scale`] by column, every value checked, and how many rows are in the range. A value
    /// that stays what it is has no edit.
    fn scale_edits(
        &self,
        list: &[Step],
        rows: &[usize],
        scale: &Scale,
    ) -> Result<(usize, Vec<Column>)> {
        self.require_editable()?;
        let by = fraction(&scale.percent)?;
        let names = &scale.columns;
        if names.is_empty() || names.len() > MOST_COLUMNS {
            return Err(refuse(format!("a scale takes 1 to {MOST_COLUMNS} columns")));
        }
        if let Some(twice) = (names.iter().enumerate()).find(|(i, c)| names[..*i].contains(c)) {
            return Err(refuse(format!("{} is named twice", twice.1)));
        }
        for column in names {
            self.refuse_key_copy(list, column)?;
            // A name the list has no column of is refused, not counted as rows without the value.
            self.column_texts(list, &[], column)?;
        }
        let kept = self.rows_within(list, rows, scale.within.as_ref())?;
        // A row the list does not have is refused: only a value its row has no place for is counted as missing below.
        self.rows_there(list, &kept)?;
        let mut columns = Vec::with_capacity(names.len());
        for column in names {
            let mut part = Column {
                column: column.clone(),
                without: 0,
                changed: Vec::new(),
            };
            for &r in &kept {
                let path = cell_path(list, r, column);
                let (current, decimals) = match self.number_at(&path) {
                    Ok((Some(current), decimals)) => (current, decimals),
                    Ok((None, _)) => {
                        return Err(refuse(format!(
                            "{column} is not a number: only number columns are scaled"
                        )));
                    }
                    // An item without the record this value is in has none.
                    Err(_) => {
                        part.without += 1;
                        continue;
                    }
                };
                let told = |e| refuse(format!("{column} of row {r}: {e}"));
                let (new, rounded) =
                    scaled_text(current, by, scale.rounding, decimals).map_err(told)?;
                let edit = self.edit_alone(&path, &new).map_err(told)?;
                if self.stores_another(&edit) {
                    part.changed.push(Scaled {
                        row: r,
                        edit,
                        old: show_scalar(current),
                        new,
                        rounded,
                    });
                }
            }
            columns.push(part);
        }
        Ok((kept.len(), columns))
    }
}

/// Where the value of `column` in row `row` of `list` is.
fn cell_path(list: &[Step], row: usize, column: &str) -> Vec<Step> {
    let mut path = list.to_vec();
    path.push(Step::Index(row));
    // A list of plain numbers has one column, the value itself.
    if column != "value" {
        path.push(Step::Field(column.to_owned()));
    }
    path
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_percent_is_an_exact_fraction() {
        assert_eq!(fraction("110").unwrap(), (110, 100));
        assert_eq!(fraction(" 112.5 ").unwrap(), (1125, 1000));
        assert_eq!(fraction("0.0001").unwrap(), (1, 1_000_000));
        for bad in [
            "", "abc", "-10", "1e3", "1.23456", "1.", ".5", "0", "0.0", "1234567",
        ] {
            assert!(fraction(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn whole_numbers_are_scaled_without_the_error_of_decimals() {
        // 2765 * 1.1 is 3041.5: in f64 it is 3041.5000000000005, and 4.35 * 100 is 434.99999999999994.
        let by = fraction("110").unwrap();
        assert_eq!(times(2765, by, Rounding::Nearest), Some((3042, true)));
        assert_eq!(times(2765, by, Rounding::Down), Some((3041, true)));
        assert_eq!(times(2765, by, Rounding::Up), Some((3042, true)));
        assert_eq!(times(100, by, Rounding::Down), Some((110, false)));
        // A half goes away from 0, on both sides of it; Down and Up are the whole numbers beside the result.
        let half = fraction("50").unwrap();
        assert_eq!(times(5, half, Rounding::Nearest), Some((3, true)));
        assert_eq!(times(-5, half, Rounding::Nearest), Some((-3, true)));
        assert_eq!(times(-5, half, Rounding::Down), Some((-3, true)));
        assert_eq!(times(-5, half, Rounding::Up), Some((-2, true)));
        assert_eq!(times(i128::MAX, by, Rounding::Nearest), None);
        assert_eq!(
            times(i128::from(u64::MAX), by, Rounding::Up).unwrap().0,
            20_291_418_481_080_506_777
        );
    }
}
