//! Connections to the old server's databases: SQL Server ([`mssql`]), PostgreSQL
//! ([`postgres`]) or a SQLite file ([`sqlite`]), from a client's Databases root. The password is asked each time: it
//! reaches the driver for the one attempt and is zeroed when the attempt ends; it is never kept, shown, logged, put in
//! words or written. Read only:
//! PostgreSQL's sessions start read only, and no statement that changes a database is sent while Writing is off
//! ([`Session::write`]; Writing is switched on per connection, never kept). Before any row is
//! read, the catalog says whether the database is the old server's (`Items`, `Mobs`, `MobItems`, `ProductList`, in one
//! schema, in any letter case); a refusal keeps nothing. Words that hold the password, in any letter case, are never
//! shown: only where the attempt stopped is said.

pub(crate) mod browse;
pub(crate) mod dump;
pub(crate) mod edit;
#[cfg(test)]
mod edit_real_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod fake_db;
#[cfg(test)]
mod grade_tests;
pub(crate) mod grades;
#[cfg(test)]
mod guard_tests;
pub(crate) mod marks;
#[cfg(test)]
mod marks_tests;
#[cfg(test)]
mod monster_ex_tests;
#[cfg(test)]
mod monster_source_ep8_tests;
#[cfg(test)]
mod monster_source_tests;
pub(crate) mod mssql;
pub(crate) mod postgres;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod remote_tests;
pub(crate) mod review;
#[cfg(test)]
mod review_tests;
pub(crate) mod rows;
#[cfg(test)]
mod rows_tests;
pub(crate) mod save;
#[cfg(test)]
mod save_tests;
pub(crate) mod script;
pub(crate) mod skill;
#[cfg(test)]
mod skill_tests;
pub(crate) mod sqlite;
#[cfg(test)]
mod sqlite_tests;
pub(crate) mod sync;
#[cfg(test)]
mod sync_real_tests;
#[cfg(test)]
mod sync_tests;
#[cfg(test)]
mod tests;
pub(crate) mod typed_kept;
#[cfg(test)]
mod typed_kept_tests;
mod undo;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Deserialize;
use zeroize::Zeroizing;

use super::setup::{self, Connection, ConnectionState, Engine, SetupView};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// A connection's job counts these steps: reached (signed in, catalog read), then checked and kept.
pub(crate) const STEPS: usize = 2;

/// The old server's tables a database must hold, in one schema (plan).
const OLD_SERVER: [&str; 4] = ["Items", "Mobs", "MobItems", "ProductList"];

/// A live connection as the studio uses it: the catalog, statements that read (browse and compare), and
/// statements that change the database (only through [`Session::write`], in one transaction). Every value goes as a
/// parameter, apart from the statement's text. The engine's driver in the app ([`engine`]), a fake in tests.
pub(crate) trait Link: Send {
    /// Every table and view as (schema, name), as the catalog spells them: no row of them is read.
    fn tables(&mut self) -> Result<Vec<(String, String)>, String>;
    /// Runs one statement that reads; its rows, each value as text (the statement casts every column to text).
    fn query(
        &mut self,
        statement: &str,
        params: &[Value],
    ) -> Result<Vec<Vec<Option<String>>>, String>;
    /// Sends one statement that changes the database; the rows it changed.
    fn execute(&mut self, statement: &str, params: &[Value]) -> Result<u64, String>;
    /// Begins, commits or rolls back the one transaction a save runs in.
    fn transaction(&mut self, step: Txn) -> Result<(), String>;
    /// Runs one statement that reads, its rows given to `each` one by one until it says no. A value of more than `most`
    /// bytes, or a text that is none, comes as the reason why.
    fn rows(
        &mut self,
        statement: &str,
        _most: usize,
        each: &mut dyn FnMut(Vec<Cell>) -> bool,
    ) -> Result<(), String> {
        for row in self.query(statement, &[])? {
            if !each(row.into_iter().map(Ok).collect()) {
                break;
            }
        }
        Ok(())
    }
    /// What ends a statement in its middle, where the driver can; `None`: nothing does.
    fn stop_by(&mut self, _stop: Option<Stop>) {}
    /// Whether the last call found the connection itself gone: no later statement can be answered.
    fn gone(&self) -> bool {
        false
    }
}

pub(crate) use script::{Txn, Value};

/// A value read by [`Link::rows`]; `Err`: why it cannot be.
pub(crate) type Cell = Result<Option<String>, String>;

/// How a long read is told to end ([`stop`]): the stops that came for its connection, and those before it began.
#[derive(Clone)]
pub(crate) struct Stop {
    came: Arc<AtomicU64>,
    before: u64,
}

impl Stop {
    /// One nobody asks for.
    #[cfg(test)]
    pub(crate) fn never() -> Self {
        Self {
            came: Arc::default(),
            before: 0,
        }
    }

    pub(crate) fn asked(&self) -> bool {
        self.came.load(Ordering::SeqCst) != self.before
    }
}

/// Where an attempt stopped: all a failure says when its own words cannot be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Fields,
    Connect,
    /// Windows did not accept the server's certificate.
    Certificate,
    /// The server offers no encryption.
    NoEncryption,
    SignIn,
    Database,
    Catalog,
    Refusal,
}

/// What a Connect says when Windows does not accept the server's certificate: fixed words, which the dialog knows to
/// offer its choice by (`db.ts`), and which hold nothing typed.
pub(crate) const CERTIFICATE: &str = "Windows did not accept this server's certificate (made by the server itself \
     or by an authority this PC does not trust, made for another name, or out of date), so nothing of the sign-in was \
     sent";
/// What a Connect says when the server offers no encryption: fixed words, as [`CERTIFICATE`].
pub(crate) const NO_ENCRYPTION: &str =
    "This server offers no encryption, so nothing of the sign-in was sent";

/// Windows' certificate errors, as their codes show in a TLS failure's words ("os error N"), whatever the language:
/// CERT_E_UNTRUSTEDROOT, CERT_E_UNTRUSTEDCA, CERT_E_CHAINING, CERT_E_CN_NO_MATCH, CERT_E_EXPIRED, CERT_E_WRONG_USAGE,
/// SEC_E_UNTRUSTED_ROOT, SEC_E_WRONG_PRINCIPAL, SEC_E_CERT_EXPIRED, SEC_E_CERT_UNKNOWN. A revoked one is not among
/// them: it is never offered to be trusted.
const CERTIFICATE_CODES: [&str; 10] = [
    "-2146762487",
    "-2146762478",
    "-2146762486",
    "-2146762481",
    "-2146762495",
    "-2146762480",
    "-2146893019",
    "-2146893022",
    "-2146893016",
    "-2146893017",
];

/// How a Connect is secured, chosen for that Connect only and never kept: Windows checks the server's
/// certificate unless the user ticks, after a refusal, trusting the server's own certificate or no encryption.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Security {
    #[default]
    Checked,
    TrustCertificate,
    Unencrypted,
}

impl Stage {
    const ALL: [Stage; 8] = [
        Stage::Fields,
        Stage::Connect,
        Stage::Certificate,
        Stage::NoEncryption,
        Stage::SignIn,
        Stage::Database,
        Stage::Catalog,
        Stage::Refusal,
    ];

    /// The error code of a failure at this stage.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Stage::Fields => "invalid_input",
            Stage::Connect => "connect",
            Stage::Certificate => "certificate",
            Stage::NoEncryption => "no_encryption",
            Stage::SignIn => "sign_in",
            Stage::Database => "database",
            Stage::Catalog => "catalog",
            Stage::Refusal => "refused",
        }
    }

    /// All a failure at this stage says when its words hold the password.
    pub(crate) fn hidden(self) -> String {
        let said = match self {
            Stage::Fields => {
                return "The connection's fields are not right; their words are not shown. Nothing was sent."
                    .to_owned();
            }
            // Fixed words, holding nothing typed: the same either way.
            Stage::Certificate => CERTIFICATE,
            Stage::NoEncryption => NO_ENCRYPTION,
            Stage::Connect => "Reaching the server failed; its words are not shown",
            Stage::SignIn => "Signing in failed; its words are not shown",
            Stage::Database => "Opening the database failed; its words are not shown",
            Stage::Catalog => "Reading the catalog failed; its words are not shown",
            Stage::Refusal => "The database was refused; its words are not shown",
        };
        format!("{said}. Nothing was read.")
    }
}

/// A driver's failure: where it stopped, and its words.
pub(crate) type Failed = (Stage, String);

/// What connects to `connection`, with the password if one is given (never for Windows sign-in).
pub(crate) type Connector =
    fn(&Connection, Option<&str>, Security) -> Result<Box<dyn Link>, Failed>;

/// Whether a TLS failure's words name one of Windows' certificate errors (an untrusted or self-made root, another
/// name, an expired or revoked one), by their codes, which no language changes.
pub(crate) fn certificate_refused(text: &str) -> bool {
    CERTIFICATE_CODES
        .iter()
        .any(|code| text.contains(&format!("os error {code})")))
}

/// A connection reached: its link, and its catalog as (schema, name).
type Reached = (Box<dyn Link>, Vec<(String, String)>);

/// The engine's own driver.
pub(crate) fn engine(
    connection: &Connection,
    password: Option<&str>,
    security: Security,
) -> Result<Box<dyn Link>, Failed> {
    match connection.engine {
        Engine::SqlServer => mssql::connect(connection, password, security),
        Engine::Postgres => postgres::connect(connection, password, security),
        Engine::Sqlite => sqlite::connect(connection),
    }
}

/// One open connection: the old server's schema and tables, as the catalog spelt them when it connected.
pub(crate) struct Session {
    pub(crate) engine: Engine,
    pub(crate) schema: String,
    pub(crate) tables: Vec<String>,
    link: Box<dyn Link>,
    /// Writing: off at each Connect, switched per connection and never kept. While off, no statement that
    /// changes the database is sent.
    writing: Arc<AtomicBool>,
    /// The link was lost ([`Link::gone`]): the connection counts as closed, so it can be connected again.
    gone: Arc<AtomicBool>,
    /// The number of a monster list's first row in this database, with the open table and the revision it was found at
    /// (`monster_ex/source.rs`); forgotten at a save.
    pub(crate) first: Option<((u64, u64), Option<usize>)>,
    /// While a long read runs: what ends it.
    stop: Option<Stop>,
}

/// The words when Writing is off.
pub(crate) const READ_ONLY: &str = "This connection is read only: nothing was sent to the database. Switch Writing on \
     for it first";

impl Session {
    fn read_only() -> CommandError {
        CommandError::new("read_only", READ_ONLY)
    }

    pub(crate) fn writing(&self) -> bool {
        self.writing.load(Ordering::SeqCst)
    }

    /// Runs `statement`, which reads.
    pub(crate) fn read(
        &mut self,
        statement: &str,
        params: &[Value],
    ) -> CommandResult<Vec<Vec<Option<String>>>> {
        self.go_on()?;
        let read = self.link.query(statement, params);
        self.told(read)
    }

    /// [`Link::rows`].
    fn rows(
        &mut self,
        statement: &str,
        most: usize,
        each: &mut dyn FnMut(Vec<Cell>) -> bool,
    ) -> CommandResult<()> {
        self.go_on()?;
        let read = self.link.rows(statement, most, each);
        self.told(read)
    }

    fn go_on(&self) -> CommandResult<()> {
        match self.stop.as_ref().is_some_and(Stop::asked) {
            true => Err(CommandError::new("cancelled", "Cancelled")),
            false => Ok(()),
        }
    }

    /// Lets `stop` end what is read from here on.
    fn stop_by(&mut self, stop: Option<Stop>) {
        self.link.stop_by(stop.clone());
        self.stop = stop;
    }

    /// Sends `statement`, which changes the database, only with Writing on; refused in words while read only.
    pub(crate) fn write(&mut self, statement: &str, params: &[Value]) -> CommandResult<u64> {
        if !self.writing() {
            return Err(Self::read_only());
        }
        let written = self.link.execute(statement, params);
        self.told(written)
    }

    /// A step of the save's transaction; one begins only with Writing on.
    pub(crate) fn transaction(&mut self, step: Txn) -> CommandResult<()> {
        if step == Txn::Begin && !self.writing() {
            return Err(Self::read_only());
        }
        let done = self.link.transaction(step);
        self.told(done)
    }

    /// The driver's answer, and whether its connection is still there.
    fn told<T>(&self, answer: Result<T, String>) -> CommandResult<T> {
        if answer.is_err() && self.link.gone() {
            self.gone.store(true, Ordering::SeqCst);
        }
        answer.map_err(|e| CommandError::new("database", e))
    }
}

/// The open connections, by the client's work folder (its place) and the connection: closed by Disconnect and at exit.
struct Live {
    work: PathBuf,
    connection: Connection,
    /// Shared with what reads or writes through it, so a statement never holds [`LIVE`]'s lock.
    session: Arc<Mutex<Session>>,
    writing: Arc<AtomicBool>,
    gone: Arc<AtomicBool>,
    /// The stops so far ([`Stop`]).
    stops: Arc<AtomicU64>,
}

impl Live {
    /// Whether this is `work`'s `connection`, open. One whose link was lost is kept only until the next Connect or
    /// Disconnect takes it away.
    fn is(&self, work: &Path, connection: &Connection) -> bool {
        self.work == work && &self.connection == connection && !self.gone.load(Ordering::SeqCst)
    }
}

static LIVE: Mutex<Vec<Live>> = Mutex::new(Vec::new());

/// Every Disconnect so far, and the studio closing, counted under [`LIVE`]'s lock: an attempt that saw one begin keeps
/// nothing. shortcut: a Disconnect of any client ends every attempt then running; count by client if that matters.
static DISCONNECTS: AtomicU64 = AtomicU64::new(0);

fn live() -> MutexGuard<'static, Vec<Live>> {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A name quoted for `engine`'s statements: `[name]` for SQL Server, `"name"` for PostgreSQL, the closing mark doubled.
pub(crate) fn quote(engine: Engine, name: &str) -> String {
    match engine {
        Engine::SqlServer => format!("[{}]", name.replace(']', "]]")),
        Engine::Postgres | Engine::Sqlite => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

/// Where `connection` is, as words say it: the database on its host and port, or a SQLite file's path.
fn place(connection: &Connection) -> String {
    match connection.engine {
        Engine::Sqlite => connection.database.clone(),
        _ => format!(
            "{} on {}:{}",
            connection.database, connection.host, connection.port
        ),
    }
}

/// The job's name for connecting to `connection`; a plain one when the connection's fields hold the password.
pub(crate) fn label(connection: &Connection, password: Option<&str>) -> String {
    shown(
        format!("Connecting to {}", place(connection)),
        password,
        "Connecting to a database",
    )
}

/// `connection` and whether a password came, checked before anything is sent: the words of the first problem.
pub(crate) fn checked(connection: &Connection, password: Option<&str>) -> CommandResult<()> {
    problem(connection, password).map_or(Ok(()), |why| {
        Err(CommandError::new(
            Stage::Fields.code(),
            shown(
                format!("{why}. Nothing was sent."),
                password,
                &Stage::Fields.hidden(),
            ),
        ))
    })
}

fn problem(connection: &Connection, password: Option<&str>) -> Option<String> {
    if connection.engine == Engine::Sqlite {
        return sqlite::problem(connection, password);
    }
    let host = connection.host.as_str();
    if host.trim().is_empty() {
        return Some("Give the database server's host (127.0.0.1 on this PC)".into());
    }
    if host.contains('\\') {
        return Some(format!(
            "{host} names an instance: give the server's host and the instance's TCP port instead. An instance name \
             finds no port while SQL Server Browser is off; SQL Server Configuration Manager shows the port under \
             TCP/IP, IP Addresses, IPAll"
        ));
    }
    if host.chars().any(char::is_whitespace) {
        return Some(format!("The host \"{host}\" has a space in it"));
    }
    if connection.port == 0 {
        return Some(
            "Give the server's port (SQL Server 1433, PostgreSQL 5432, unless changed)".into(),
        );
    }
    if connection.database.trim().is_empty() {
        return Some("Give the database's name (PS_GameDefs)".into());
    }
    if connection.engine == Engine::SqlServer && connection.user.is_empty() {
        return password.map(|_| "Windows sign-in sends no password: leave it empty".into());
    }
    if connection.user.trim().is_empty() {
        return Some("Give the user to sign in with".into());
    }
    if password.is_none_or(str::is_empty) {
        return Some("Give the password: it is asked each time and never kept".into());
    }
    None
}

/// `words` as they are, or only `instead` when they hold the password in any letter case. A driver's words, a
/// catalog's names or a typed field can carry it, and any mark left in its place would show where it was, so nothing of
/// them is kept. No password, or an empty one, holds nothing.
fn shown(words: String, password: Option<&str>, instead: &str) -> String {
    let mut words = Zeroizing::new(words);
    let held = password.filter(|p| !p.is_empty()).is_some_and(|p| {
        Zeroizing::new(words.to_lowercase()).contains(Zeroizing::new(p.to_lowercase()).as_str())
    });
    if held {
        instead.to_owned()
    } else {
        std::mem::take(&mut *words)
    }
}

/// Connects the client open as `id` to `connection` through `connector`, as a job: reached, checked, kept open read
/// only, then recorded in the client's setup. `Ok(None)`: a Cancel came first and nothing was kept. `done` ends the
/// job's Cancel; one taken before it closes what was kept. The password is zeroed when the attempt ends, whatever its
/// end, and no words that hold it leave here.
#[allow(clippy::too_many_arguments)]
pub(crate) fn connect(
    state: &AppState,
    id: u64,
    connection: Connection,
    password: Option<Zeroizing<String>>,
    connector: Connector,
    security: Security,
    cancel: &AtomicBool,
    tell: impl Fn(usize),
    done: impl Fn(),
) -> CommandResult<Option<String>> {
    let given = password.clone();
    let given = given.as_ref().map(|p| p.as_str());
    let label = label(&connection, given);
    let ended = attempt(
        state, id, connection, password, connector, security, cancel, &tell, &done,
    );
    done();
    let ended = match ended {
        Ok(words) => {
            Ok(words.map(|w| shown(w, given, "Connected read only; its words are not shown.")))
        }
        Err(e) => {
            let instead = Stage::ALL
                .into_iter()
                .find(|s| s.code() == e.code)
                .map_or_else(
                    || {
                        "The connection failed; its words are not shown. Nothing was kept."
                            .to_owned()
                    },
                    Stage::hidden,
                );
            Err(CommandError {
                message: shown(e.message, given, &instead),
                ..e
            })
        }
    };
    let line = match &ended {
        Ok(Some(words)) => format!("{label}: {words}"),
        Ok(None) => format!("{label}: cancelled, nothing kept"),
        Err(e) => format!("{label}: {}", e.message),
    };
    let line = shown(
        line,
        given,
        "A database connection ended; its words are not shown",
    );
    match &ended {
        Err(_) => tracing::warn!("{line}"),
        Ok(_) => tracing::info!("{line}"),
    }
    ended
}

#[allow(clippy::too_many_arguments)]
fn attempt(
    state: &AppState,
    id: u64,
    connection: Connection,
    password: Option<Zeroizing<String>>,
    connector: Connector,
    security: Security,
    cancel: &AtomicBool,
    tell: &dyn Fn(usize),
    done: &dyn Fn(),
) -> CommandResult<Option<String>> {
    checked(&connection, password.as_ref().map(|p| p.as_str()))?;
    tell(0);
    let since = DISCONNECTS.load(Ordering::SeqCst);
    let Some((link, catalog)) = reach(&connection, password, connector, security, cancel)? else {
        return Ok(None);
    };
    tell(1);
    let (schema, tables) = old_server(&connection.database, &catalog)?;
    // Read after the wait: the client's work may have moved into its project meanwhile.
    let work = setup::work_of(state, id)?;
    // The choice made after a refusal is said, never kept.
    let secured = match security {
        Security::Checked => "",
        Security::TrustCertificate => {
            ". Encrypted, trusting this server's own certificate, for this Connect only"
        }
        Security::Unencrypted => ". Not encrypted, for this Connect only",
    };
    let words = format!(
        "Connected read only to {}: {} tables in {schema}, the old server's Items, Mobs, MobItems and ProductList \
         among them{secured}",
        place(&connection),
        tables.len()
    );
    let session = Session {
        engine: connection.engine,
        schema,
        tables,
        link,
        writing: Arc::new(AtomicBool::new(false)),
        gone: Arc::default(),
        first: None,
        stop: None,
    };
    match keep(&work, &connection, session, since, cancel) {
        // Closed outside the lock.
        Ok(replaced) => drop(replaced),
        Err(refused) => {
            drop(refused);
            if cancel.load(Ordering::SeqCst) {
                return Ok(None);
            }
            return Err(CommandError::new(
                "disconnected",
                "A Disconnect came while connecting: nothing was kept",
            ));
        }
    }
    // From here the job takes no Cancel; one taken before closes what was kept.
    done();
    if cancel.load(Ordering::SeqCst) {
        close(&work, &connection);
        return Ok(None);
    }
    // Recorded last, so a Cancel never leaves a record; a setup that cannot be written keeps no connection.
    let recorded = setup::change(&work, |setup| {
        if !setup.connections.contains(&connection) {
            setup.connections.push(connection.clone());
        }
        Ok(())
    });
    if let Err(e) = recorded {
        close(&work, &connection);
        return Err(e);
    }
    tell(STEPS);
    Ok(Some(words))
}

/// Keeps `session` open for `work`, unless a Cancel came or a Disconnect began since `since`: both are looked at under
/// the lock Disconnect takes, so neither loses to an attempt that is ending. Gives back the session it replaces (one
/// already open for the same connection), or the one refused, to be closed outside the lock.
fn keep(
    work: &Path,
    connection: &Connection,
    session: Session,
    since: u64,
    cancel: &AtomicBool,
) -> Result<Option<Live>, Box<Session>> {
    let mut live = live();
    if cancel.load(Ordering::SeqCst) || DISCONNECTS.load(Ordering::SeqCst) != since {
        return Err(Box::new(session));
    }
    let replaced = live
        .iter()
        .position(|l| l.work == work && &l.connection == connection)
        .map(|i| live.swap_remove(i));
    live.push(Live {
        work: work.to_owned(),
        connection: connection.clone(),
        writing: Arc::clone(&session.writing),
        gone: Arc::clone(&session.gone),
        stops: Arc::default(),
        session: Arc::new(Mutex::new(session)),
    });
    Ok(replaced)
}

/// Closes `work`'s open `connection`.
fn close(work: &Path, connection: &Connection) {
    let closed = {
        let mut live = live();
        live.iter()
            .position(|l| l.work == work && &l.connection == connection)
            .map(|i| live.swap_remove(i))
    };
    drop(closed);
}

/// Signs in through `connector` and reads the catalog, in a thread of its own so a Cancel ends the wait at once (the
/// thread then closes what it reached). The password is moved there and zeroed when it ends; so are the driver's words.
fn reach(
    connection: &Connection,
    password: Option<Zeroizing<String>>,
    connector: Connector,
    security: Security,
    cancel: &AtomicBool,
) -> CommandResult<Option<Reached>> {
    let (sent, got) = mpsc::channel();
    let target = connection.clone();
    // The attempt's thread logs where its caller logs.
    let dispatch = tracing::dispatcher::get_default(Clone::clone);
    std::thread::Builder::new()
        .name("db-connect".into())
        .spawn(move || {
            tracing::dispatcher::with_default(&dispatch, || {
                let given = password.as_ref().map(|p| p.as_str());
                let reached = connector(&target, given, security)
                    .and_then(|mut link| match link.tables() {
                        Ok(tables) => Ok((link, tables)),
                        Err(e) => Err((Stage::Catalog, e)),
                    })
                    .map_err(|(stage, e)| (stage, Zeroizing::new(e)));
                let _ = sent.send(reached);
            });
        })?;
    loop {
        match got.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(reached)) => return Ok(Some(reached)),
            // Words that hold the password are dropped whole in `connect`.
            Ok(Err((stage, words))) => {
                return Err(CommandError::new(
                    stage.code(),
                    format!("{}. Nothing was read.", words.as_str()),
                ));
            }
            Err(RecvTimeoutError::Timeout) if cancel.load(Ordering::SeqCst) => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(CommandError::new(
                    "internal",
                    "The connection attempt stopped before it ended. Nothing was read.",
                ));
            }
        }
    }
}

/// The schema holding the old server's tables in `catalog`, and its tables; refused in words when the database lacks
/// one of the old server's tables, or holds them in more than one schema.
fn old_server(
    database: &str,
    catalog: &[(String, String)],
) -> CommandResult<(String, Vec<String>)> {
    let refuse = |why: String| {
        Err(CommandError::new(
            Stage::Refusal.code(),
            format!("{why}. Nothing was read."),
        ))
    };
    let mut schemas: Vec<&str> = catalog.iter().map(|(s, _)| s.as_str()).collect();
    schemas.sort_unstable();
    schemas.dedup();
    let holds = |schema: &str, table: &str| {
        catalog
            .iter()
            .any(|(s, n)| s == schema && n.eq_ignore_ascii_case(table))
    };
    let count = |schema: &str| OLD_SERVER.iter().filter(|t| holds(schema, t)).count();
    let whole: Vec<&str> = schemas
        .iter()
        .copied()
        .filter(|s| count(s) == OLD_SERVER.len())
        .collect();
    match whole.as_slice() {
        [schema] => {
            let mut tables: Vec<String> = catalog
                .iter()
                .filter(|(s, _)| s == schema)
                .map(|(_, name)| name.clone())
                .collect();
            tables.sort_by_key(|t| t.to_lowercase());
            Ok(((*schema).to_owned(), tables))
        }
        [] => {
            let best = schemas.iter().copied().max_by_key(|s| count(s));
            let missing: Vec<&str> = OLD_SERVER
                .iter()
                .copied()
                .filter(|t| !best.is_some_and(|b| holds(b, t)))
                .collect();
            refuse(format!(
                "{database} is not the old server's PS_GameDefs: it lacks {}",
                missing.join(", ")
            ))
        }
        several => refuse(format!(
            "{database} holds the old server's tables in more than one schema ({}): this version reads a database \
             with one",
            several.join(", ")
        )),
    }
}

/// What `connection` of the client kept in `work` is doing now.
pub(crate) fn state_of(work: &Path, connection: &Connection) -> ConnectionState {
    let live = live();
    match live.iter().find(|l| l.is(work, connection)) {
        Some(l) if l.writing.load(Ordering::SeqCst) => ConnectionState::Writing,
        Some(_) => ConnectionState::ReadOnly,
        None => ConnectionState::Offline,
    }
}

/// The open connection `index` of the client open as `id` (its place in the client's setup), and the session to read or
/// write through; refused in words when it is not open.
pub(crate) fn opened(
    state: &AppState,
    id: u64,
    index: usize,
) -> CommandResult<(Connection, Arc<Mutex<Session>>)> {
    found(state, id, index, |l| {
        (l.connection.clone(), Arc::clone(&l.session))
    })
}

/// What ends a long read of connection `index` that begins now.
pub(crate) fn stoppable(state: &AppState, id: u64, index: usize) -> CommandResult<Stop> {
    found(state, id, index, |l| Stop {
        came: Arc::clone(&l.stops),
        before: l.stops.load(Ordering::SeqCst),
    })
}

/// Ends every long read of connection `index` that runs or waits, without waiting for it.
pub(crate) fn stop(state: &AppState, id: u64, index: usize) -> CommandResult<()> {
    found(state, id, index, |l| {
        l.stops.fetch_add(1, Ordering::SeqCst);
    })
}

/// What `of` says of the open connection `index`.
fn found<T>(
    state: &AppState,
    id: u64,
    index: usize,
    of: impl FnOnce(&Live) -> T,
) -> CommandResult<T> {
    let work = setup::work_of(state, id)?;
    let view = setup::setup_of(state, id)?;
    let connection = (view.connections.get(index).map(|c| c.connection.clone()))
        .ok_or_else(|| CommandError::not_found(format!("connection {index}")))?;
    let live = live();
    let open = live
        .iter()
        .find(|l| l.is(&work, &connection))
        .ok_or_else(|| {
            CommandError::new(
                "offline",
                format!(
                    "{} is not connected: Connect… it first",
                    connection.database
                ),
            )
        })?;
    Ok(of(open))
}

/// Whether the file `path` is open as a connection of any client.
fn open_file(path: &Path) -> bool {
    let place = crate::project::comparable(path);
    let open = |l: &Live| {
        let file = Path::new(&l.connection.database);
        l.connection.engine == Engine::Sqlite && crate::project::comparable(file) == place
    };
    live().iter().any(open)
}

/// A session as one statement after another uses it; a panic in another leaves it whole, as each statement is.
pub(crate) fn lock(session: &Mutex<Session>) -> MutexGuard<'_, Session> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writing on or off for the open connection `index` of the client open as `id`: never kept, so each Connect starts
/// read only. A save running meanwhile looked at it when it began.
pub(crate) fn set_writing(
    state: &AppState,
    id: u64,
    index: usize,
    on: bool,
) -> CommandResult<SetupView> {
    let (connection, _) = opened(state, id, index)?;
    let work = setup::work_of(state, id)?;
    if let Some(l) = live().iter().find(|l| l.is(&work, &connection)) {
        l.writing.store(on, Ordering::SeqCst);
    }
    tracing::info!(
        "Writing {} for a database connection of a client",
        if on { "on" } else { "off" }
    );
    setup::setup_of(state, id)
}

/// Disconnect: closes every open connection of the client open as `id`.
pub(crate) fn disconnect(state: &AppState, id: u64) -> CommandResult<SetupView> {
    let work = setup::work_of(state, id)?;
    let closed: Vec<Live> = {
        let mut live = live();
        DISCONNECTS.fetch_add(1, Ordering::SeqCst);
        let (closed, open) = std::mem::take(&mut *live)
            .into_iter()
            .partition(|l| l.work == work);
        *live = open;
        closed
    };
    if !closed.is_empty() {
        tracing::info!(
            "Disconnected {} database connection(s) of a client",
            closed.len()
        );
    }
    // Closed outside the lock.
    drop(closed);
    setup::setup_of(state, id)
}

/// Closes every open connection: the studio is closing.
pub(crate) fn close_all() {
    let all = {
        let mut live = live();
        DISCONNECTS.fetch_add(1, Ordering::SeqCst);
        std::mem::take(&mut *live)
    };
    drop(all);
}
