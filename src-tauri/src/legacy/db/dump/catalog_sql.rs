//! The statements that ask an engine's catalog ([`super::catalog`]), SQL Server's, PostgreSQL's and SQLite's. Read only.

use super::super::{Session, Value};
use crate::error::CommandResult;
use crate::legacy::setup::Engine;

/// A column a row each: name, type, nullable, seed, step, default, computed, collation, place in the key; for SQL
/// Server then its length in bytes, precision and scale, which its type's name is put together from, and the number it
/// gave last (where no row was ever put in, the one before `IDENT_CURRENT`, the next); for PostgreSQL then the schema
/// and name of the sequence that numbers it, where this user may read it.
pub(super) const COLUMNS: [&str; 3] = [
    "SELECT CAST(c.name AS nvarchar(max)), CAST(COALESCE(b.name, t.name) AS nvarchar(max)), CAST(c.is_nullable AS \
     nvarchar(1)), CASE WHEN c.is_identity = 1 THEN COALESCE(CAST(i.seed_value AS nvarchar(40)), N'1') END, CASE \
     WHEN c.is_identity = 1 THEN COALESCE(CAST(i.increment_value AS nvarchar(40)), N'1') END, CAST(d.definition AS \
     nvarchar(max)), CAST(c.is_computed AS nvarchar(1)), CAST(c.collation_name AS nvarchar(128)), CAST(NULL AS \
     nvarchar(1)), CAST(c.max_length AS nvarchar(10)), CAST(c.precision AS nvarchar(10)), CAST(c.scale AS \
     nvarchar(10)), CASE WHEN c.is_identity = 1 THEN CAST(COALESCE(CAST(i.last_value AS decimal(38, 0)), \
     IDENT_CURRENT(QUOTENAME(@P1) + N'.' + QUOTENAME(@P2)) - CAST(i.increment_value AS decimal(38, 0))) AS \
     nvarchar(40)) END FROM sys.columns c JOIN sys.types t ON t.user_type_id = c.user_type_id LEFT JOIN sys.types b ON \
     b.user_type_id = c.system_type_id LEFT JOIN sys.identity_columns i ON i.object_id = c.object_id AND i.column_id \
     = c.column_id LEFT JOIN sys.default_constraints d ON d.parent_object_id = c.object_id AND d.parent_column_id = \
     c.column_id WHERE c.object_id = OBJECT_ID(QUOTENAME(@P1) + N'.' + QUOTENAME(@P2)) ORDER BY c.column_id",
    "SELECT a.attname::text, CASE WHEN t.typtype = 'd' THEN format_type(t.typbasetype, t.typtypmod) WHEN \
     t.typnamespace <> 'pg_catalog'::regnamespace THEN t.typnamespace::regnamespace::text || '.' || t.typname ELSE \
     format_type(a.atttypid, a.atttypmod) END, CASE WHEN a.attnotnull THEN '0' ELSE '1' END, CASE WHEN a.attidentity \
     <> '' OR pg_get_expr(d.adbin, d.adrelid) LIKE 'nextval(%' THEN COALESCE(s.seqstart, 1)::text END, \
     COALESCE(s.seqincrement, 1)::text, pg_get_expr(d.adbin, d.adrelid), CASE WHEN \
     COALESCE(to_jsonb(a)->>'attgenerated', '') <> '' THEN '1' ELSE '0' END, NULL::text, NULL::text, \
     qn.nspname::text, q.relname::text FROM pg_catalog.pg_attribute a JOIN pg_catalog.pg_class c ON c.oid = \
     a.attrelid JOIN pg_catalog.pg_namespace n ON \
     n.oid = c.relnamespace JOIN pg_catalog.pg_type t ON t.oid = a.atttypid LEFT JOIN pg_catalog.pg_attrdef d ON \
     d.adrelid = a.attrelid AND d.adnum = a.attnum LEFT JOIN pg_catalog.pg_sequence s ON s.seqrelid = \
     pg_get_serial_sequence(quote_ident(n.nspname) || '.' || quote_ident(c.relname), a.attname)::regclass LEFT \
     JOIN pg_catalog.pg_class q ON q.oid = s.seqrelid AND has_sequence_privilege(s.seqrelid, 'SELECT') LEFT JOIN \
     pg_catalog.pg_namespace qn ON qn.oid = q.relnamespace WHERE n.nspname::text = $1::text AND c.relname::text = \
     $2::text AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum",
    "SELECT name, type, CASE \"notnull\" WHEN 0 THEN '1' ELSE '0' END, NULL, NULL, dflt_value, CASE WHEN hidden > 1 \
     THEN '1' ELSE '0' END, NULL, CASE WHEN pk > 0 THEN pk END FROM pragma_table_xinfo(?2, ?1) WHERE hidden <> 1 \
     ORDER BY cid",
];

/// An index's columns in their order, a row each: the index, the column, unique, the primary key, and whether a file
/// cannot make it (only some rows, an expression, a kind of its own).
pub(super) const INDEXES: [&str; 3] = [
    "SELECT CAST(i.name AS nvarchar(max)), CAST(c.name AS nvarchar(max)), CAST(i.is_unique AS nvarchar(1)), \
     CAST(i.is_primary_key AS nvarchar(1)), CASE WHEN i.has_filter = 1 OR i.type NOT IN (1, 2) THEN N'1' ELSE N'0' \
     END FROM sys.indexes i JOIN sys.index_columns x ON x.object_id = i.object_id AND x.index_id = i.index_id JOIN \
     sys.columns c ON c.object_id = x.object_id AND c.column_id = x.column_id WHERE i.object_id = \
     OBJECT_ID(QUOTENAME(@P1) + N'.' + QUOTENAME(@P2)) AND i.name IS NOT NULL AND (x.is_included_column = 0 OR i.type \
     NOT IN (1, 2)) ORDER BY i.index_id, x.key_ordinal, x.index_column_id",
    "SELECT x.relname::text, a.attname::text, i.indisunique::int::text, i.indisprimary::int::text, CASE WHEN \
     i.indpred IS NOT NULL OR i.indexprs IS NOT NULL OR NOT i.indisvalid OR m.amname <> 'btree' THEN '1' ELSE '0' END \
     FROM pg_catalog.pg_index i JOIN pg_catalog.pg_class x ON x.oid = i.indexrelid JOIN pg_catalog.pg_am m ON m.oid = \
     x.relam JOIN pg_catalog.pg_class c ON c.oid = i.indrelid JOIN pg_catalog.pg_namespace n ON n.oid = \
     c.relnamespace CROSS JOIN LATERAL unnest(i.indkey::int2[]) WITH ORDINALITY k(n, place) LEFT JOIN \
     pg_catalog.pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = k.n AND k.n > 0 WHERE n.nspname::text = \
     $1::text AND c.relname::text = $2::text AND k.place <= COALESCE((to_jsonb(i)->>'indnkeyatts')::int, i.indnatts) \
     ORDER BY x.relname, k.place",
    "SELECT l.name, i.name, l.\"unique\", CASE l.origin WHEN 'pk' THEN 1 ELSE 0 END, CASE WHEN l.partial = 1 OR \
     i.name IS NULL THEN '1' ELSE '0' END FROM pragma_index_list(?2, ?1) l JOIN pragma_index_info(l.name, ?1) i \
     ORDER BY l.seq DESC, i.seqno",
];

/// What a file does not carry, by what it is and its name.
pub(super) fn left_out(session: &mut Session) -> CommandResult<Vec<(String, String)>> {
    let statement = match session.engine {
        Engine::SqlServer => {
            "SELECT CASE WHEN o.type = 'V' THEN N'views' WHEN o.type IN ('P', 'PC') THEN N'procedures' WHEN o.type IN \
             ('TR', 'TA') THEN N'triggers' WHEN o.type = 'F' THEN N'foreign keys' WHEN o.type = 'C' THEN N'checks' \
             ELSE N'functions' END, CAST(o.name AS nvarchar(max)) FROM sys.objects o JOIN sys.schemas s ON \
             s.schema_id = o.schema_id WHERE s.name = @P1 AND o.is_ms_shipped = 0 AND o.type IN ('V', 'P', 'PC', \
             'TR', 'TA', 'F', 'C', 'FN', 'IF', 'TF') UNION ALL SELECT N'tables of other schemas', CAST(y.name + N'.' + \
             x.name AS nvarchar(max)) FROM sys.tables x JOIN sys.schemas y ON y.schema_id = x.schema_id WHERE y.name <> \
             @P1 AND x.is_ms_shipped = 0 ORDER BY 1, 2"
        }
        Engine::Postgres => {
            "SELECT what, name FROM (SELECT n.oid AS of, CASE WHEN c.relkind = 'f' THEN 'foreign tables' ELSE 'views' \
             END AS what, c.relname::text AS name FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid = \
             c.relnamespace WHERE c.relkind IN ('v', 'm', 'f') UNION ALL SELECT p.pronamespace, 'functions', \
             p.proname::text FROM pg_catalog.pg_proc p UNION ALL SELECT c.relnamespace, 'triggers', t.tgname::text \
             FROM pg_catalog.pg_trigger t JOIN pg_catalog.pg_class c ON c.oid = t.tgrelid WHERE NOT t.tgisinternal \
             UNION ALL SELECT k.connamespace, CASE k.contype WHEN 'f' THEN 'foreign keys' ELSE 'checks' END, \
             k.conname::text FROM pg_catalog.pg_constraint k WHERE k.contype IN ('f', 'c')) o JOIN \
             pg_catalog.pg_namespace s ON s.oid = o.of WHERE s.nspname::text = $1::text UNION ALL SELECT 'tables of \
             other schemas', n.nspname::text || '.' || c.relname::text FROM pg_catalog.pg_class c JOIN \
             pg_catalog.pg_namespace n ON n.oid = c.relnamespace WHERE c.relkind IN ('r', 'p') AND NOT c.relispartition \
             AND n.nspname::text <> $1::text AND n.nspname <> 'information_schema' AND NOT starts_with(n.nspname::text, \
             'pg_') ORDER BY 1, 2"
        }
        Engine::Sqlite => {
            "SELECT CASE type WHEN 'view' THEN 'views' ELSE 'triggers' END, name FROM main.sqlite_master WHERE type IN \
             ('view', 'trigger') AND ?1 = 'main' UNION ALL SELECT 'virtual tables', name FROM pragma_table_list WHERE \
             schema = ?1 AND type = 'virtual' UNION ALL SELECT DISTINCT 'foreign keys', m.name || ' to ' || \
             f.\"table\" FROM main.sqlite_master m JOIN pragma_foreign_key_list(m.name) f WHERE m.type = 'table' \
             ORDER BY 1, 2"
        }
    };
    let rows = session.read(statement, &[Value::Text(session.schema.clone())])?;
    Ok((rows.into_iter())
        .filter_map(|r| match r.as_slice() {
            [Some(what), Some(name)] => Some((what.clone(), name.clone())),
            _ => None,
        })
        .collect())
}

/// The tables a delete reaches through another's foreign key, as (the table, the one whose rows follow).
pub(super) fn followers(session: &mut Session) -> CommandResult<Vec<(String, String)>> {
    let statement = match session.engine {
        Engine::SqlServer => {
            "SELECT CAST(OBJECT_NAME(k.referenced_object_id) AS nvarchar(max)), CAST(OBJECT_NAME(k.parent_object_id) \
             AS nvarchar(max)) FROM sys.foreign_keys k WHERE k.delete_referential_action <> 0 AND \
             OBJECT_SCHEMA_NAME(k.referenced_object_id) = @P1"
        }
        Engine::Postgres => {
            "SELECT c.relname::text, p.relname::text FROM pg_catalog.pg_constraint k JOIN pg_catalog.pg_class c ON \
             c.oid = k.confrelid JOIN pg_catalog.pg_class p ON p.oid = k.conrelid JOIN pg_catalog.pg_namespace n ON \
             n.oid = c.relnamespace WHERE k.contype = 'f' AND k.confdeltype IN ('c', 'n', 'd') AND n.nspname::text = \
             $1::text"
        }
        Engine::Sqlite => {
            "SELECT f.\"table\", m.name FROM main.sqlite_master m JOIN pragma_foreign_key_list(m.name) f WHERE m.type \
             = 'table' AND f.on_delete NOT IN ('NO ACTION', 'RESTRICT') AND ?1 = 'main'"
        }
    };
    let rows = session.read(statement, &[Value::Text(session.schema.clone())])?;
    Ok((rows.into_iter())
        .filter_map(|r| match r.as_slice() {
            [Some(table), Some(other)] => Some((table.clone(), other.clone())),
            _ => None,
        })
        .collect())
}

/// A type of SQL Server in whole: its name, with the length (`-1`: any) or the digits it takes.
pub(super) fn sql_server_type(
    name: &str,
    length: Option<String>,
    precision: Option<String>,
    scale: Option<String>,
) -> String {
    let number = |t: Option<String>| t.and_then(|t| t.parse::<i32>().ok()).unwrap_or_default();
    let (length, precision, scale) = (number(length), number(precision), number(scale));
    let sized = |n: i32| match length {
        -1 => format!("{name}(max)"),
        _ => format!("{name}({n})"),
    };
    match name {
        "varchar" | "char" | "varbinary" | "binary" => sized(length),
        "nvarchar" | "nchar" => sized(length / 2),
        "decimal" | "numeric" => format!("{name}({precision},{scale})"),
        "datetime2" | "time" | "datetimeoffset" => format!("{name}({scale})"),
        _ => name.to_owned(),
    }
}
