//! Helpers shared by several modules' tests.

use studio_formats::tables::Step;

/// A path into a table's tree: a number is a row, anything else a field.
pub(crate) fn steps(path: &[&str]) -> Vec<Step> {
    path.iter()
        .map(|s| {
            s.parse()
                .map_or_else(|_| Step::Field((*s).to_owned()), Step::Index)
        })
        .collect()
}
