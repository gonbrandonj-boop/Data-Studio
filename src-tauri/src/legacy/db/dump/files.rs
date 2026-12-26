//! Where a save goes: nothing is under its own name before all of it is there ([`Partial`]), a folder never mixes with
//! files that were in it, and no file that is open as a connection is written over.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use super::ddl::unseen;
use super::invalid;
use super::scripted::Out;
use crate::error::{CommandError, CommandResult};
use crate::file_io::today;
use crate::legacy::setup::Engine;

/// The longest part of a file's name that comes from the database.
const NAME: usize = 100;

/// A file or folder while it is made, beside where it goes; gone with what is in it when it is not finished.
pub(super) struct Partial {
    pub path: PathBuf,
    to: PathBuf,
    done: bool,
}

impl Partial {
    pub(super) fn beside(to: &Path) -> CommandResult<Self> {
        let name =
            (to.file_name()).ok_or_else(|| invalid(format!("{} names no file", to.display())))?;
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let path = to.with_file_name(format!("{}.{millis}.part", name.to_string_lossy()));
        if path.exists() {
            return Err(invalid(format!("{} is there already", path.display())));
        }
        Ok(Self {
            path,
            to: to.to_owned(),
            done: false,
        })
    }

    /// Gives it its name: in the place of the file that had it (the window asked), or of an empty folder.
    pub(super) fn finish(mut self) -> CommandResult<()> {
        let renamed = match self.path.is_dir() && self.to.is_dir() {
            // Only an empty folder goes.
            true => std::fs::remove_dir(&self.to),
            false => Ok(()),
        };
        renamed
            .and_then(|()| studio_formats::share::replace(&self.path, &self.to))
            .map_err(|e| {
                let to = self.to.display();
                CommandError::new(
                    "io",
                    format!("{to} could not be written ({e}): nothing was saved"),
                )
            })?;
        self.done = true;
        Ok(())
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        if self.done || !self.path.exists() {
            return;
        }
        let gone = match self.path.is_dir() {
            true => std::fs::remove_dir_all(&self.path),
            false => std::fs::remove_file(&self.path),
        };
        if let Err(e) = gone {
            tracing::warn!("an unfinished save of a database stays: {e}");
        }
    }
}

/// A script on its way to the disk. UTF-8; SQL Server's tools know it as that by the mark at its start.
pub(super) struct ScriptFile(BufWriter<std::fs::File>);

impl ScriptFile {
    pub(super) fn create(path: &Path, engine: Engine) -> CommandResult<Self> {
        let mut file = BufWriter::new(std::fs::File::create_new(path)?);
        if engine == Engine::SqlServer {
            file.write_all("\u{FEFF}".as_bytes())?;
        }
        Ok(Self(file))
    }

    pub(super) fn finish(mut self) -> CommandResult<()> {
        self.0.flush()?;
        self.0.get_ref().sync_all()?;
        Ok(())
    }
}

impl Out for ScriptFile {
    fn put(&mut self, sql: &str) -> CommandResult<()> {
        Ok(self.0.write_all(sql.as_bytes())?)
    }
}

/// `name` as a part of a file's name on Windows.
pub(super) fn safe(name: &str) -> String {
    let odd = |c: char| unseen(c) || r#"<>:"/\|?*"#.contains(c);
    let letters = name.chars().take(NAME);
    let safe: String = letters.map(|c| if odd(c) { '_' } else { c }).collect();
    safe.trim().to_owned()
}

/// The file of the `n`th (from 1) of `count` tables: the number keeps two names apart that Windows takes for one
/// (`Items`, `items`) or for a device (`aux`).
pub(super) fn table_file(n: usize, count: usize, table: &str) -> String {
    let width = count.to_string().len().max(2);
    format!("{n:0width$}-{}.sql", safe(table))
}

/// The new folder for a file a table: `<database>-<dialect>-<full|changes>-<date>`.
pub(super) fn folder(database: &str, to: Engine, full: bool) -> String {
    let dialect = match to {
        Engine::SqlServer => "sqlserver",
        Engine::Postgres => "postgresql",
        Engine::Sqlite => "sqlite",
    };
    let what = if full { "full" } else { "changes" };
    // Windows takes `con.x` for a device whatever follows the point, and a name of points for another folder.
    let database = safe(database).replace('.', "_");
    format!("{database}-{dialect}-{what}-{}", today())
}

/// The database's name in files: a SQLite file's without its folders, which are the user's own.
pub(super) fn short(engine: Engine, database: &str) -> String {
    let stem = Path::new(database).file_stem();
    let stem = stem.filter(|_| engine == Engine::Sqlite);
    stem.map_or(database.to_owned(), |n| n.to_string_lossy().into_owned())
}

fn in_a_folder(path: &Path) -> CommandResult<()> {
    match path.is_absolute() && path.parent().is_some_and(Path::is_dir) {
        true => Ok(()),
        false => Err(invalid(format!(
            "{} is not in a folder of this PC",
            path.display()
        ))),
    }
}

/// Refuses `path` for a file before anything is read.
pub(super) fn refuse_file(path: &Path, database: bool) -> CommandResult<()> {
    in_a_folder(path)?;
    let shown = path.display();
    if path.is_dir() {
        return Err(invalid(format!(
            "{shown} is a folder: give the file's name"
        )));
    }
    if super::super::open_file(path) {
        return Err(invalid(format!(
            "{shown} is open as a database connection: save under another name"
        )));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let name = name.unwrap_or_default();
    // What another program has not yet put into a file it has open: it would go into the new one.
    let beside = |end: &str| path.with_file_name(format!("{name}{end}"));
    let journal = beside("-journal");
    if database
        && (beside("-wal").exists()
            || journal.exists() && !super::super::sqlite::harmless(&journal))
    {
        return Err(invalid(format!(
            "Another program has {shown} open, or stopped while it wrote to it: save under another name"
        )));
    }
    Ok(())
}

/// Refuses `path` for a folder of files before anything is read: it must be new, or empty.
pub(super) fn refuse_folder(path: &Path) -> CommandResult<()> {
    in_a_folder(path)?;
    if path.is_file() || (path.is_dir() && std::fs::read_dir(path)?.next().is_some()) {
        return Err(invalid(format!(
            "{} is there already and not empty: rename it or choose another folder",
            path.display()
        )));
    }
    Ok(())
}
