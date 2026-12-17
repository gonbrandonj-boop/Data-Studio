//! A script as a whole: one transaction however a tool runs the file, with what stops it where it does not fit.

use std::collections::HashSet;

use super::super::quote;
use super::super::script::{Target, comment};
use super::catalog::{Column, Table};
use super::ddl;
use super::kind::TEXT;
use super::value::literal;
use super::write::{Notes, other_type};
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;

/// Where statements go: a file, or a database being made.
pub(super) trait Out {
    fn put(&mut self, sql: &str) -> CommandResult<()>;
}

/// One script, or one database file.
pub(super) struct Script<'a> {
    out: &'a mut dyn Out,
    pub target: &'a Target,
    /// The batches so far: each says its number at its end, so that one that did not run is found (SQL Server).
    batch: u32,
    /// The checks so far (SQLite, [`CHECKS`]).
    checks: u64,
}

/// SQLite's record of what each statement did. A check that fails puts nothing into it and has only its name as words;
/// a tool that goes on after an error comes to the last check, which counts the others and takes everything back, so
/// that nothing is left for the `COMMIT` after it.
const CHECKS: &str = "CREATE TEMP TABLE studio_found (
  found INTEGER CONSTRAINT \"a row to change is not there, or is there more than once\" CHECK (found = 1),
  same INTEGER CONSTRAINT \"the table has other rows than when it was compared\" CHECK (same = 1),
  put INTEGER CONSTRAINT \"rows could not be put in\" CHECK (put = 1),
  free INTEGER CONSTRAINT \"a table of that name is there already\" CHECK (free = 1),
  made INTEGER CONSTRAINT \"a table or its indexes could not be made\" CHECK (made = 1),
  whole INTEGER CONSTRAINT \"something in this file failed: all of it is taken back\" CHECK (whole = 1)
);
INSERT INTO temp.studio_found (whole) VALUES (1), (1);
";

/// What SQL Server is told before anything else: a text too long or a number too large is an error and is not cut, a
/// name in double quotes is a name, and an error takes everything back.
const SETTINGS: &str = "SET NOCOUNT ON;\nSET XACT_ABORT ON;\nSET ANSI_NULLS ON;\nSET ANSI_PADDING ON;\nSET \
     ANSI_WARNINGS ON;\nSET ARITHABORT ON;\nSET CONCAT_NULL_YIELDS_NULL ON;\nSET NUMERIC_ROUNDABORT OFF;\nSET \
     QUOTED_IDENTIFIER ON;\nSET IMPLICIT_TRANSACTIONS OFF;\nGO\nSET CONTEXT_INFO 0x00000000;\nBEGIN TRANSACTION;\nGO\n";

impl<'a> Script<'a> {
    /// A script of `target` with `header` first, its transaction begun.
    pub(super) fn begin(
        out: &'a mut dyn Out,
        target: &'a Target,
        header: &[String],
    ) -> CommandResult<Self> {
        // Before the first letter of a name: psql sends the header too, in the console's own code page until told.
        if target.engine == Engine::Postgres {
            out.put("SET client_encoding = 'UTF8';\n")?;
        }
        for line in header {
            out.put(&remark(line))?;
        }
        out.put(match target.engine {
            Engine::SqlServer => SETTINGS,
            Engine::Postgres => "SET standard_conforming_strings = on;\nBEGIN;\n",
            Engine::Sqlite => "BEGIN;\n",
        })?;
        if target.engine == Engine::Sqlite {
            out.put(CHECKS)?;
        }
        Ok(Self {
            out,
            target,
            batch: 0,
            checks: 1,
        })
    }

    /// Statements that run together. For SQL Server a batch of their own, and after it one that looks whether they ran:
    /// after an error (or a batch that could not even be read, which takes nothing back) nothing more runs.
    pub(super) fn put(&mut self, sql: &str) -> CommandResult<()> {
        self.out.put(sql)?;
        if self.target.engine == Engine::SqlServer {
            self.batch += 1;
            let mark = format!("0x{:08X}", self.batch);
            self.out.put(&format!(
                "SET CONTEXT_INFO {mark};\nGO\nIF @@TRANCOUNT > 0 AND ISNULL(SUBSTRING(CONTEXT_INFO(), 1, 4), 0x00) <> \
                 {mark} ROLLBACK TRANSACTION;\nIF @@TRANCOUNT = 0 SET NOEXEC ON;\nGO\n"
            ))?;
        }
        Ok(())
    }

    /// Puts a check into a script for SQLite: that `is`, in SQL, named by the column `what` of [`CHECKS`]. Two rows each,
    /// so that the `changes()` a statement leaves that could not even be read, the last check's, are never the one of a
    /// statement that changes one row.
    fn check(&mut self, what: &str, is: &str) -> CommandResult<()> {
        if self.target.engine != Engine::Sqlite {
            return Ok(());
        }
        self.checks += 1;
        self.out.put(&format!(
            "INSERT INTO temp.studio_found ({what}) SELECT {is} UNION ALL SELECT 1;\n"
        ))
    }

    /// [`Self::put`] for a statement that changes `rows` rows; SQLite checks that it did (`what` of [`CHECKS`]).
    pub(super) fn counted(&mut self, sql: &str, rows: u64, what: &str) -> CommandResult<()> {
        if rows == 2 && self.target.engine == Engine::Sqlite {
            self.out.put("DELETE FROM temp.studio_found WHERE 0;\n")?;
        }
        self.put(sql)?;
        self.check(what, &format!("changes() = {rows}"))
    }

    /// Stops the script in a database SQL Server has for itself: sqlcmd is in `master` when it is told none. PostgreSQL's
    /// `postgres` may be where the user has the tables.
    pub(super) fn guard(&mut self) -> CommandResult<()> {
        let words = "This is a database of the server''s own, not yours: name yours with -d. Nothing is changed";
        match self.target.engine {
            Engine::SqlServer => self.put(&format!(
                "IF DB_NAME() IN (N'master', N'tempdb', N'model', N'msdb')\nBEGIN\nROLLBACK \
                 TRANSACTION;\nRAISERROR(N'{words}', 16, 1);\nRETURN;\nEND;\n"
            )),
            Engine::Postgres | Engine::Sqlite => Ok(()),
        }
    }

    /// Ends the transaction, with `notes` found while its rows were written after it.
    pub(super) fn end(self, notes: &[String]) -> CommandResult<()> {
        let last = format!(
            "INSERT OR ROLLBACK INTO temp.studio_found (whole) SELECT count(*) = {} FROM temp.studio_found;\nDROP TABLE \
             temp.studio_found;\nCOMMIT;\n",
            2 * self.checks
        );
        self.out.put(match self.target.engine {
            Engine::SqlServer => "COMMIT TRANSACTION;\nGO\nSET NOEXEC OFF;\nGO\n",
            Engine::Postgres => "COMMIT;\n",
            Engine::Sqlite => &last,
        })?;
        for note in notes {
            self.out.put(&remark(note))?;
        }
        Ok(())
    }

    /// Makes the schema the tables go into, where the engine has any and it may not be there.
    pub(super) fn schema(&mut self) -> CommandResult<()> {
        let name = quote(self.target.engine, &self.target.schema);
        match self.target.engine {
            Engine::Postgres => self.put(&format!("CREATE SCHEMA IF NOT EXISTS {name};\n")),
            Engine::SqlServer if self.target.schema != "dbo" => {
                let text = |t: &str| literal(TEXT, Engine::SqlServer, t);
                let made = text(&self.target.schema).and_then(|n| {
                    Ok(format!(
                        "IF SCHEMA_ID({n}) IS NULL EXEC({});\n",
                        text(&format!("CREATE SCHEMA {name}"))?
                    ))
                });
                let made = made.map_err(|why| CommandError::new("invalid_input", why))?;
                self.put(&made)
            }
            _ => Ok(()),
        }
    }

    /// Makes `table`, empty; its indexes come after its rows ([`Self::indexes`]).
    pub(super) fn table(&mut self, table: &Table, notes: &mut Notes) -> CommandResult<()> {
        let (sql, left) = ddl::create(self.target, table);
        for words in left {
            notes.add(format!("Left out: {words}"));
        }
        for column in &table.columns {
            if let Some(words) = other_type(table, column, self.target.engine) {
                notes.add(words);
            }
        }
        let name = self.sqlite_text(&table.name)?;
        self.check(
            "free",
            &format!(
                "(SELECT count(*) = 0 FROM main.sqlite_master WHERE name = {name} COLLATE NOCASE)"
            ),
        )?;
        self.put(&sql)
    }

    /// A name as SQLite's catalog has it, in a literal.
    fn sqlite_text(&self, name: &str) -> CommandResult<String> {
        literal(TEXT, Engine::Sqlite, &self.target.raw(name))
            .map_err(|why| CommandError::new("invalid_input", why))
    }

    pub(super) fn indexes(
        &mut self,
        table: &Table,
        taken: &mut HashSet<String>,
    ) -> CommandResult<()> {
        let all = ddl::create_indexes(self.target, table, taken);
        for sql in &all {
            self.put(sql)?;
        }
        let name = self.sqlite_text(&table.name)?;
        self.check(
            "made",
            &format!(
                "(SELECT total(type = 'table') = 1 AND total(type = 'index') = {} FROM main.sqlite_master WHERE tbl_name = \
                 {name} COLLATE NOCASE AND type IN ('table', 'index') AND sql IS NOT NULL)",
                all.len()
            ),
        )
    }

    /// The number `column` of the new `table` gives its next row: the one its source would give. `brought`: the farthest
    /// one a row brought with it, and whether there were rows.
    pub(super) fn next_number(
        &mut self,
        table: &Table,
        column: &Column,
        (brought, any): (Option<i64>, bool),
    ) -> CommandResult<()> {
        let to = self.target.engine;
        let (Some((seed, step)), Some(last)) = (column.identity, column.last) else {
            return self.sequence(table, column, brought);
        };
        if !ddl::numbers(table, column, to) {
            return Ok(());
        }
        let text =
            |t: &str| literal(TEXT, to, t).map_err(|why| CommandError::new("invalid_input", why));
        let begun = if step < 0 { last <= seed } else { last >= seed };
        let next = last.saturating_add(step);
        let sql = match to {
            Engine::SqlServer if any && begun && brought == Some(last) => return Ok(()),
            Engine::SqlServer if !any && next == seed => return Ok(()),
            // In a table no row was ever put into, the number told is the next one itself.
            Engine::SqlServer => format!(
                "DBCC CHECKIDENT ({}, RESEED, {}) WITH NO_INFOMSGS;\n",
                text(&self.target.table(&table.name))?,
                if any { last } else { next }
            ),
            Engine::Postgres => format!(
                "SELECT pg_catalog.setval(s::regclass, {}, {begun}) FROM pg_catalog.pg_get_serial_sequence({}, {}) AS s \
                 WHERE s IS NOT NULL;\n",
                if begun { last } else { next },
                text(&self.target.table(&table.name))?,
                text(&self.target.raw(&column.name))?,
            ),
            Engine::Sqlite if last <= brought.unwrap_or(0) => return Ok(()),
            Engine::Sqlite => {
                let name = text(&self.target.raw(&table.name))?;
                let sql = format!(
                    "DELETE FROM main.sqlite_sequence WHERE name = {name};\nINSERT INTO main.sqlite_sequence (name, seq) \
                     VALUES ({name}, {last});\n"
                );
                return self.counted(&sql, 1, "put");
            }
        };
        self.put(&sql)
    }

    /// PostgreSQL's number for the next row, past `last`, the farthest a row brought with it.
    pub(super) fn sequence(
        &mut self,
        table: &Table,
        column: &Column,
        last: Option<i64>,
    ) -> CommandResult<()> {
        let (Some((seed, step)), Some(last)) = (column.identity, last) else {
            return Ok(());
        };
        let past = if step < 0 { last <= seed } else { last >= seed };
        if self.target.engine != Engine::Postgres || !past {
            return Ok(());
        }
        let text = |t: &str| {
            literal(TEXT, Engine::Postgres, t)
                .map_err(|why| CommandError::new("invalid_input", why))
        };
        let sql = format!(
            "SELECT pg_catalog.setval(s::regclass, {last}) FROM pg_catalog.pg_get_serial_sequence({}, {}) AS s WHERE s IS \
             NOT NULL AND {last} {} COALESCE(pg_catalog.pg_sequence_last_value(s::regclass), {});\n",
            text(&self.target.table(&table.name))?,
            text(&self.target.raw(&column.name))?,
            if step < 0 { "<" } else { ">" },
            i128::from(last) - i128::from(step.signum()),
        );
        self.put(&sql)
    }
}

/// A line of a comment no tool reads anything in: what could end it is a blank, and sqlcmd replaces `$(…)` there too.
pub(super) fn remark(words: &str) -> String {
    comment(&words.replace(ddl::unseen, " ").replace("$(", "$ ("))
}
