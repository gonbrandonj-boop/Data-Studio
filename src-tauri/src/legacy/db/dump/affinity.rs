//! A column of a SQLite file in another SQLite file: what its type makes of a value stays the same.

use super::kind::Kind;
use crate::legacy::setup::Engine;

/// What SQLite makes of a value put into a column, by the letters of the column's type.
/// <https://www.sqlite.org/datatype3.html#determination_of_column_affinity>
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Affinity {
    Integer,
    Text,
    Blob,
    /// As `Blob`, of a column without a type.
    None,
    Real,
    Numeric,
}

impl Affinity {
    fn of(declared: &str) -> Self {
        let upper = declared.to_uppercase();
        let has = |words: &[&str]| words.iter().any(|w| upper.contains(w));
        match () {
            () if has(&["INT"]) => Self::Integer,
            () if has(&["CHAR", "CLOB", "TEXT"]) => Self::Text,
            () if has(&["BLOB"]) => Self::Blob,
            () if upper.is_empty() => Self::None,
            () if has(&["REAL", "FLOA", "DOUB"]) => Self::Real,
            () => Self::Numeric,
        }
    }

    /// A type that is no [`Kind`], so that its values are looked at again.
    fn name(self) -> &'static str {
        match self {
            Self::Integer => "any int",
            Self::Text => "any text",
            Self::Blob => "any blob",
            Self::None => "",
            Self::Real => "any real",
            Self::Numeric => "any",
        }
    }
}

/// The type for another SQLite file of a column one declares as `declared`, in the studio's words: the same kind, in
/// which SQLite makes the same of every value.
pub(super) fn again(declared: &str) -> String {
    let like = Affinity::of(declared);
    let name = match Kind::of(Engine::Sqlite, declared) {
        Kind::Other | Kind::RowVersion => return like.name().to_owned(),
        kind => kind.name(Engine::Sqlite),
    };
    let bare = (name.strip_prefix("text "))
        .or_else(|| name.strip_prefix("blob "))
        .map(str::to_owned);
    ([Some(name), bare].into_iter().flatten())
        .find(|name| Affinity::of(name) == like)
        .unwrap_or_else(|| like.name().to_owned())
}
