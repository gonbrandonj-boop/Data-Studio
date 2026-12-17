//! What a data table has that its records cannot say, and what its records say that it has no column for (the lists a
//! change of format shows before it writes).

use super::{CODE, Db, Key};

impl Db<'_> {
    /// The fields of the spec the data file has no column for, each once, with every place they have in the record.
    pub fn missing(&self) -> Vec<(&str, usize, usize)> {
        let fields = self.spec.fields.iter();
        let missing = fields.filter(|(name, ..)| self.column(name).is_none());
        missing
            .map(|(name, at, width)| (name.as_str(), *at, *width))
            .collect()
    }

    /// Per column a field reads, the held rows whose cell is too large for its width in the record (the first place of a
    /// column named twice is the one read).
    pub fn cut_cells(&self) -> Vec<(String, usize, Vec<Key>)> {
        let Ok(keys) = self.key_columns() else {
            return Vec::new();
        };
        let mut out: Vec<(String, usize, Vec<Key>)> = Vec::new();
        for (name, _, width) in &self.spec.fields {
            let Some(column) = self.column(name) else {
                continue;
            };
            if out.iter().any(|(n, ..)| n == name) || *width >= 8 {
                continue;
            }
            let bits = 8 * *width as u32;
            let fits = |v: i64| v < 1 << bits && v >= -(1 << (bits - 1));
            let rows = self.data.rows.iter();
            let cut: Vec<Key> = rows
                .filter(|r| !fits(r.cells[column]))
                .map(|r| keys.iter().map(|&k| r.cells[k]).collect())
                .filter(|key: &Key| self.holds(key))
                .collect();
            if !cut.is_empty() {
                out.push((name.clone(), *width, cut));
            }
        }
        out
    }

    /// The columns no key, field or the code column reads: a new row has 0 in them.
    fn unread_at(&self) -> Vec<usize> {
        let Ok(keys) = self.key_columns() else {
            return Vec::new();
        };
        let read = |c: usize| {
            keys.contains(&c)
                || self.data.columns[c] == CODE
                || self
                    .spec
                    .fields
                    .iter()
                    .any(|(n, ..)| self.column(n) == Some(c))
        };
        (0..self.data.columns.len()).filter(|&c| !read(c)).collect()
    }

    /// The names of [`Self::unread`]'s columns, every one of them.
    pub fn unread_columns(&self) -> Vec<&str> {
        let at = self.unread_at().into_iter();
        at.map(|c| self.data.columns[c].as_str()).collect()
    }

    /// The columns no key, field or the code column reads, with the held rows where they are not 0.
    pub fn unread(&self) -> Vec<(String, Vec<Key>)> {
        let Ok(keys) = self.key_columns() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for c in self.unread_at() {
            let rows = self.data.rows.iter().filter(|r| r.cells[c] != 0);
            let rows: Vec<Key> = rows
                .map(|r| keys.iter().map(|&k| r.cells[k]).collect())
                .filter(|key: &Key| self.holds(key))
                .collect();
            if !rows.is_empty() {
                out.push((self.data.columns[c].clone(), rows));
            }
        }
        out
    }
}
