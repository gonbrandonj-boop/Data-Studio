//! A column's type, the same for the three engines: read from any catalog's words ([`Kind::of`]), and written in any
//! engine's ([`Kind::name`]). [`Kind::within`] says which type an engine keeps it in when it has none as wide.

use super::super::browse;
use crate::legacy::setup::Engine;

/// The most a text of an index or a key may be long in SQL Server: 900 bytes.
const SQL_SERVER_KEY: u32 = 450;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A whole number of so many bytes; one byte is SQL Server's `tinyint`, 0 to 255.
    Int(u8),
    Bool,
    /// Its digits, and how many of them follow the point; `None`: as many as a value has.
    Decimal(Option<(u16, u16)>),
    Money,
    Real,
    Float,
    /// `len` letters (`None`: any number); `wide`: any letter, not only those of a code page.
    Text {
        len: Option<u32>,
        wide: bool,
        fixed: bool,
    },
    Date,
    /// SQL Server's `datetime`: thousandths of a second.
    DateTime,
    /// With so many digits of a second.
    DateTime2(u8),
    SmallDateTime,
    Time(u8),
    Offset(u8),
    Uuid,
    Bytes {
        len: Option<u32>,
        fixed: bool,
    },
    /// A number the server itself gives each row as it changes: never written.
    RowVersion,
    /// One of [`OWN`], which no other engine has.
    Own(Engine, &'static str),
    Other,
}

/// Any letter, any length: what holds every value as text.
pub(super) const TEXT: Kind = Kind::Text {
    len: None,
    wide: true,
    fixed: false,
};

/// Types only their own engine has, whose values go as text: [`Kind::Own`] holds one of these words.
const OWN: &[(Engine, &str)] = &[
    (Engine::SqlServer, "xml"),
    (Engine::Postgres, "xml"),
    (Engine::Postgres, "json"),
    (Engine::Postgres, "jsonb"),
    (Engine::Postgres, "inet"),
    (Engine::Postgres, "cidr"),
    (Engine::Postgres, "macaddr"),
    (Engine::Postgres, "macaddr8"),
    (Engine::Postgres, "interval"),
    (Engine::Postgres, "oid"),
    (Engine::Postgres, "time with time zone"),
    (Engine::Postgres, "tsvector"),
    (Engine::Postgres, "tsquery"),
    (Engine::Postgres, "bit varying"),
    (Engine::Postgres, "point"),
    (Engine::Postgres, "line"),
    (Engine::Postgres, "lseg"),
    (Engine::Postgres, "box"),
    (Engine::Postgres, "path"),
    (Engine::Postgres, "polygon"),
    (Engine::Postgres, "circle"),
    (Engine::Postgres, "int4range"),
    (Engine::Postgres, "int8range"),
    (Engine::Postgres, "numrange"),
    (Engine::Postgres, "daterange"),
    (Engine::Postgres, "tsrange"),
    (Engine::Postgres, "tstzrange"),
    (Engine::Postgres, "smallint[]"),
    (Engine::Postgres, "integer[]"),
    (Engine::Postgres, "bigint[]"),
    (Engine::Postgres, "numeric[]"),
    (Engine::Postgres, "real[]"),
    (Engine::Postgres, "double precision[]"),
    (Engine::Postgres, "boolean[]"),
    (Engine::Postgres, "text[]"),
    (Engine::Postgres, "character varying[]"),
    (Engine::Postgres, "bytea[]"),
    (Engine::Postgres, "uuid[]"),
    (Engine::Postgres, "date[]"),
    (Engine::Postgres, "timestamp without time zone[]"),
    (Engine::Postgres, "timestamp with time zone[]"),
    (Engine::Postgres, "interval[]"),
    (Engine::Postgres, "inet[]"),
    (Engine::Postgres, "json[]"),
    (Engine::Postgres, "jsonb[]"),
    (Engine::Postgres, "oid[]"),
];

impl Kind {
    /// The kind of `declared`, a whole type as `engine`'s catalog spells it (`nvarchar(50)`, `numeric(19,4)`).
    pub(super) fn of(engine: Engine, declared: &str) -> Self {
        let lower = declared.to_lowercase();
        if let Some((of, name)) = (OWN.iter()).find(|(of, name)| *of == engine && *name == lower) {
            return Kind::Own(*of, name);
        }
        if lower.ends_with(']') {
            return Kind::Other;
        }
        let args: Vec<&str> = match (lower.split_once('('), lower.rfind(')')) {
            (Some((name, _)), Some(end)) if end > name.len() => {
                lower[name.len() + 1..end].split(',').collect()
            }
            _ => Vec::new(),
        };
        let number = |at: usize| args.get(at).and_then(|a| a.trim().parse::<u32>().ok());
        let digits = |most: u8| number(0).and_then(|n| u8::try_from(n).ok()).unwrap_or(most);
        // A code page is SQL Server's alone, and SQLite fills no `char` or `binary` up to its length.
        let fills = engine != Engine::Sqlite;
        let text = |wide: bool, fixed: bool, len: Option<u32>| Kind::Text {
            len,
            wide: wide || engine != Engine::SqlServer,
            fixed: fixed && fills,
        };
        let zoned = lower.contains("with time zone");
        let name = browse::base(declared);
        let name = name
            .trim_end_matches(" without time zone")
            .trim_end_matches(" with time zone");
        match name {
            "tinyint" => Kind::Int(1),
            "smallint" | "int2" => Kind::Int(2),
            "int" | "integer" | "int4" | "mediumint" => Kind::Int(4),
            "bigint" | "int8" => Kind::Int(8),
            // PostgreSQL's `bit` is a row of bits.
            "bit" if engine != Engine::Postgres => Kind::Bool,
            "bool" | "boolean" => Kind::Bool,
            "decimal" | "numeric" | "dec" | "num" | "number" => {
                let digits = number(0).and_then(|p| u16::try_from(p).ok());
                let after = number(1).map_or(Some(0), |s| u16::try_from(s).ok());
                let given = args.len() < 2 || number(1).is_some();
                Kind::Decimal(digits.zip(after).filter(|_| given))
            }
            "money" | "smallmoney" => Kind::Money,
            "float4" => Kind::Real,
            // SQLite's are all as wide as the others' `float`.
            "real" if engine != Engine::Sqlite => Kind::Real,
            "float" if engine != Engine::Sqlite && number(0).is_some_and(|n| n <= 24) => Kind::Real,
            "real" | "float" | "float8" | "double" | "double precision" => Kind::Float,
            "nvarchar" | "sysname" => text(true, false, number(0)),
            "varchar" | "character varying" => text(false, false, number(0)),
            "nchar" => text(true, true, number(0).or(Some(1))),
            "char" | "character" | "bpchar" => text(false, true, number(0).or(Some(1))),
            "ntext" => text(true, false, None),
            "text" | "clob" => text(false, false, None),
            "name" if engine == Engine::Postgres => text(true, false, Some(63)),
            "date" => Kind::Date,
            "datetime" => Kind::DateTime,
            "smalldatetime" => Kind::SmallDateTime,
            "datetime2" => Kind::DateTime2(digits(7)),
            "timestamp" if engine == Engine::SqlServer => Kind::RowVersion,
            "rowversion" => Kind::RowVersion,
            "timestamp" if zoned => Kind::Offset(digits(6)),
            "timestamp" => Kind::DateTime2(digits(6)),
            "time" if zoned => Kind::Other,
            "time" => Kind::Time(digits(match engine {
                Engine::Postgres => 6,
                _ => 7,
            })),
            "datetimeoffset" => Kind::Offset(digits(7)),
            "timestamptz" => Kind::Offset(digits(6)),
            "uniqueidentifier" | "uuid" => Kind::Uuid,
            "binary" => Kind::Bytes {
                len: number(0).or(Some(1)),
                fixed: fills,
            },
            "varbinary" => Kind::Bytes {
                len: number(0),
                fixed: false,
            },
            "image" | "bytea" | "blob" => Kind::Bytes {
                len: None,
                fixed: false,
            },
            _ => Kind::Other,
        }
    }

    /// This kind with every digit of a second a text has, however few the column takes.
    pub(super) fn exact(self) -> Self {
        match self {
            Kind::DateTime | Kind::DateTime2(_) => Kind::DateTime2(u8::MAX),
            Kind::Time(_) => Kind::Time(u8::MAX),
            Kind::Offset(_) => Kind::Offset(u8::MAX),
            _ => self,
        }
    }

    /// The kind `to` keeps this one in: itself, or the one that holds every value of it. Only the digits of a second
    /// after the sixth have no place in PostgreSQL.
    pub(super) fn within(self, to: Engine) -> Self {
        match (self, to) {
            (Kind::Own(of, _), _) if of == to => self,
            (Kind::Other | Kind::Own(..) | Kind::RowVersion, _) => TEXT,
            (Kind::DateTime2(p), Engine::Postgres) => Kind::DateTime2(p.min(6)),
            (Kind::Time(p), Engine::Postgres) => Kind::Time(p.min(6)),
            (Kind::Offset(p), Engine::Postgres) => Kind::Offset(p.min(6)),
            (Kind::Decimal(None), Engine::SqlServer) => TEXT,
            (Kind::Decimal(Some((p, s))), Engine::SqlServer) if p > 38 || s > p => TEXT,
            (Kind::Decimal(Some((p, s))), Engine::Postgres) if p > 1000 || s > p => {
                Kind::Decimal(None)
            }
            (Kind::Text { len, wide, fixed }, Engine::SqlServer) => {
                let most = if wide { 4000 } else { 8000 };
                let len = len.filter(|n| *n <= most);
                Kind::Text {
                    len,
                    wide,
                    fixed: fixed && len.is_some(),
                }
            }
            (Kind::Bytes { len, fixed }, Engine::SqlServer) => {
                let len = len.filter(|n| *n <= 8000);
                Kind::Bytes {
                    len,
                    fixed: fixed && len.is_some(),
                }
            }
            _ => self,
        }
    }

    /// [`Self::within`] for a column of a key or an index: SQL Server takes no text of any length in one.
    pub(super) fn within_key(self, to: Engine) -> Self {
        match (self.within(to), to) {
            (
                Kind::Text {
                    len: None, wide, ..
                },
                Engine::SqlServer,
            ) => Kind::Text {
                len: Some(SQL_SERVER_KEY),
                wide,
                fixed: false,
            },
            (kind, _) => kind,
        }
    }

    /// This kind, one [`Self::within`] gave for `to`, as `to` spells it.
    pub(super) fn name(self, to: Engine) -> String {
        match to {
            Engine::SqlServer => self.sql_server(),
            Engine::Postgres => self.postgres(),
            Engine::Sqlite => self.sqlite(),
        }
    }

    fn sql_server(self) -> String {
        let sized = |name: &str, len: Option<u32>| match len {
            Some(n) => format!("{name}({n})"),
            None => format!("{name}(max)"),
        };
        match self {
            Kind::Int(1) => "tinyint".into(),
            Kind::Int(2) => "smallint".into(),
            Kind::Int(4) => "int".into(),
            Kind::Int(_) => "bigint".into(),
            Kind::Bool => "bit".into(),
            Kind::Decimal(digits) => {
                let (p, s) = digits.unwrap_or((38, 10));
                format!("decimal({p},{s})")
            }
            Kind::Money => "money".into(),
            Kind::Real => "real".into(),
            Kind::Float => "float".into(),
            Kind::Text { len, wide, fixed } => {
                let n = if wide { "n" } else { "" };
                let var = if fixed { "" } else { "var" };
                sized(&format!("{n}{var}char"), len)
            }
            Kind::Date => "date".into(),
            Kind::DateTime => "datetime".into(),
            Kind::DateTime2(p) => format!("datetime2({p})"),
            Kind::SmallDateTime => "smalldatetime".into(),
            Kind::Time(p) => format!("time({p})"),
            Kind::Offset(p) => format!("datetimeoffset({p})"),
            Kind::Uuid => "uniqueidentifier".into(),
            Kind::Bytes { len, fixed } => sized(if fixed { "binary" } else { "varbinary" }, len),
            Kind::Own(Engine::SqlServer, name) => name.into(),
            Kind::RowVersion | Kind::Own(..) | Kind::Other => "nvarchar(max)".into(),
        }
    }

    /// A `varchar(n)` of SQL Server counts bytes, PostgreSQL's letters: `n` letters hold whatever `n` bytes did.
    fn postgres(self) -> String {
        match self {
            Kind::Int(1 | 2) => "smallint".into(),
            Kind::Int(4) => "integer".into(),
            Kind::Int(_) => "bigint".into(),
            Kind::Bool => "boolean".into(),
            Kind::Decimal(Some((p, s))) => format!("numeric({p},{s})"),
            Kind::Decimal(None) => "numeric".into(),
            Kind::Money => "numeric(19,4)".into(),
            Kind::Real => "real".into(),
            Kind::Float => "double precision".into(),
            Kind::Text {
                len: Some(n),
                fixed,
                ..
            } => format!("{}({n})", if fixed { "char" } else { "varchar" }),
            Kind::Date => "date".into(),
            Kind::DateTime => "timestamp(3)".into(),
            // Six digits are what it takes when none are named.
            Kind::DateTime2(6..) => "timestamp".into(),
            Kind::Time(6..) => "time".into(),
            Kind::Offset(6..) => "timestamp with time zone".into(),
            Kind::DateTime2(p) => format!("timestamp({p})"),
            Kind::SmallDateTime => "timestamp(0)".into(),
            Kind::Time(p) => format!("time({p})"),
            Kind::Offset(p) => format!("timestamp({p}) with time zone"),
            Kind::Uuid => "uuid".into(),
            Kind::Bytes { .. } => "bytea".into(),
            Kind::Own(Engine::Postgres, name) => name.into(),
            Kind::Text { len: None, .. } | Kind::RowVersion | Kind::Own(..) | Kind::Other => {
                "text".into()
            }
        }
    }

    /// A type SQLite changes no value in, and by whose name the studio knows the kind again: whole numbers as whole
    /// numbers, and `text` first where SQLite would turn digits into a float, `blob` for bytes
    /// ([`browse::known`]).
    fn sqlite(self) -> String {
        match self {
            Kind::Real => "float(24)".into(),
            Kind::Decimal(Some((p, s))) => format!("text numeric({p},{s})"),
            Kind::Decimal(None) => "text numeric".into(),
            Kind::Text {
                len: Some(n),
                fixed,
                ..
            } => format!("{}({n})", if fixed { "char" } else { "varchar" }),
            Kind::Text { len: None, .. } | Kind::RowVersion | Kind::Own(..) | Kind::Other => {
                "text".into()
            }
            Kind::Uuid => "text uuid".into(),
            Kind::Bytes { len: None, .. } => "blob".into(),
            Kind::Bytes { .. } => format!("blob {}", self.sql_server()),
            Kind::Int(_) | Kind::Bool | Kind::Float => self.sql_server(),
            Kind::Money
            | Kind::Date
            | Kind::DateTime
            | Kind::DateTime2(_)
            | Kind::SmallDateTime
            | Kind::Time(_)
            | Kind::Offset(_) => format!("text {}", self.sql_server()),
        }
    }
}
