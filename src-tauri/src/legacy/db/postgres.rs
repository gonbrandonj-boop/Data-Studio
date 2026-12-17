//! PostgreSQL through postgres 0.19, which runs on a tokio runtime of its own. The session starts read only
//! (`default_transaction_read_only`), checked before the catalog is read. On this PC it connects as it always did;
//! elsewhere over TLS (postgres-native-tls), the certificate checked by Windows for the name typed, unless the
//! user ticked trusting the server's own certificate or no encryption for this Connect.

use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;

use postgres::config::SslMode;
use postgres::error::{Severity, SqlState};
use postgres_native_tls::MakeTlsConnector;
use tokio_native_tls::native_tls::TlsConnector;

use postgres::types::{ToSql, Type};

use super::{CERTIFICATE, Failed, Link, NO_ENCRYPTION, Security, Stage, Txn, Value};
use crate::legacy::setup::Connection;

/// How long reaching the server and signing in may take; a statement, twice that.
const WAIT: Duration = Duration::from_secs(15);
const READ_ONLY: &str = "-c default_transaction_read_only=on -c statement_timeout=30000";

pub(super) struct Pg {
    client: postgres::Client,
    gone: bool,
}

impl Pg {
    /// A driver's failure in words, and whether the connection outlived it: closed, broken on the way, or ended by the
    /// server with its error.
    fn told(&mut self, error: &postgres::Error) -> String {
        let broken = std::error::Error::source(error).is_some_and(|e| e.is::<std::io::Error>());
        let ended = error.as_db_error().is_some_and(|e| {
            matches!(e.parsed_severity(), Some(Severity::Fatal | Severity::Panic))
        });
        self.gone = error.is_closed() || broken || ended;
        error.to_string()
    }
}

/// The words when nothing listens at `connection`'s host and port.
pub(super) fn not_listening(connection: &Connection) -> String {
    format!(
        "PostgreSQL isn't listening at {}:{}: check that it runs and give its port (5432 unless it was changed)",
        connection.host, connection.port
    )
}

pub(super) fn connect(
    connection: &Connection,
    password: Option<&str>,
    security: Security,
) -> Result<Box<dyn Link>, Failed> {
    let place = format!("{}:{}", connection.host, connection.port);
    let here = addresses(connection, &place)?;
    let elsewhere = here.iter().any(|ip| !ip.is_loopback());
    connect_to(connection, password, security, &here, elsewhere)
}

/// Connects to `here`, the addresses `connection`'s host names; `elsewhere` when one is not on this PC.
pub(super) fn connect_to(
    connection: &Connection,
    password: Option<&str>,
    security: Security,
    here: &[IpAddr],
    elsewhere: bool,
) -> Result<Box<dyn Link>, Failed> {
    let place = format!("{}:{}", connection.host, connection.port);
    let mut config = postgres::Config::new();
    // The driver connects to these addresses only, never the name again: its socket's peer is one of them.
    for ip in here {
        config.host(&connection.host).hostaddr(*ip);
    }
    config
        .port(connection.port)
        .dbname(&connection.database)
        .user(&connection.user)
        .application_name(crate::edition::NAME)
        .options(READ_ONLY)
        .connect_timeout(WAIT);
    if let Some(password) = password {
        config.password(password);
    }
    // Elsewhere, the TLS handshake comes before anything of the sign-in is sent; "Require" never falls back to none.
    let trust = match security {
        _ if !elsewhere => None,
        Security::Checked => Some(false),
        Security::TrustCertificate => Some(true),
        Security::Unencrypted => None,
    };
    let connected = match trust {
        None => config.connect(postgres::NoTls),
        Some(trust) => {
            let tls = TlsConnector::builder()
                .danger_accept_invalid_certs(trust)
                .build()
                .map_err(|e| (Stage::Connect, format!("TLS could not start: {e}")))?;
            config
                .ssl_mode(SslMode::Require)
                .connect(MakeTlsConnector::new(tls))
        }
    };
    let mut client = connected.map_err(|e| failed(&e, connection, &place))?;
    drop(config);
    let on: String = client
        .query_one("SHOW transaction_read_only", &[])
        .and_then(|row| row.try_get(0))
        .map_err(|e| {
            (
                Stage::Database,
                format!("PostgreSQL at {place} could not be read: {e}"),
            )
        })?;
    if on != "on" {
        return Err((
            Stage::Database,
            format!(
                "PostgreSQL at {place} did not start the session read only, so the studio stops here"
            ),
        ));
    }
    Ok(Box::new(Pg {
        client,
        gone: false,
    }))
}

/// Where a failed connection stopped, in words. The driver's own words leave out their cause, which says whether
/// Windows refused the certificate or the server offers no encryption.
fn failed(error: &postgres::Error, connection: &Connection, place: &str) -> Failed {
    if refused(error) {
        return (Stage::Connect, not_listening(connection));
    }
    let cause = std::error::Error::source(error).map(ToString::to_string);
    match cause.as_deref() {
        Some(cause) if super::certificate_refused(cause) => {
            (Stage::Certificate, CERTIFICATE.into())
        }
        // tokio-postgres's words when the server answers a request for TLS with none.
        Some("server does not support TLS") => (Stage::NoEncryption, NO_ENCRYPTION.into()),
        Some(cause) => (
            stage_of(error),
            format!("PostgreSQL at {place} refused: {error}: {cause}"),
        ),
        None => (
            stage_of(error),
            format!("PostgreSQL at {place} refused: {error}"),
        ),
    }
}

/// The addresses `connection`'s host names, found once here: the driver connects to these only, never the name again,
/// so whether one is elsewhere is known before anything is sent.
pub(super) fn addresses(connection: &Connection, place: &str) -> Result<Vec<IpAddr>, Failed> {
    let found: Vec<IpAddr> = (connection.host.as_str(), connection.port)
        .to_socket_addrs()
        .map_err(|e| (Stage::Connect, format!("{place} cannot be found: {e}")))?
        .map(|address| address.ip())
        .collect();
    if found.is_empty() {
        return Err((Stage::Connect, format!("{place} cannot be found")));
    }
    Ok(found)
}

/// Where a failed connect stopped: the server's answer says whether it was the sign-in or the database.
fn stage_of(error: &postgres::Error) -> Stage {
    match error.code() {
        Some(code) if *code == SqlState::INVALID_CATALOG_NAME => Stage::Database,
        Some(_) => Stage::SignIn,
        None => Stage::Connect,
    }
}

/// Whether `error` is a refused connection: nothing listens there.
fn refused(error: &postgres::Error) -> bool {
    let mut cause = std::error::Error::source(error);
    while let Some(e) = cause {
        if e.downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == std::io::ErrorKind::ConnectionRefused)
        {
            return true;
        }
        cause = e.source();
    }
    false
}

impl Link for Pg {
    fn tables(&mut self) -> Result<Vec<(String, String)>, String> {
        // pg_catalog lists every table and view, whatever the user may read (information_schema would hide some).
        self.client
            .query(
                "SELECT n.nspname, c.relname FROM pg_catalog.pg_class c \
                 JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
                 WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f')",
                &[],
            )
            .and_then(|rows| {
                rows.iter()
                    .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
                    .collect()
            })
            .map_err(|e| format!("the database's tables could not be listed: {e}"))
    }

    fn query(
        &mut self,
        statement: &str,
        params: &[Value],
    ) -> Result<Vec<Vec<Option<String>>>, String> {
        let prepared = self.client.prepare(statement).map_err(|e| self.told(&e))?;
        let params = typed(prepared.params(), params)?;
        let params: Vec<&(dyn ToSql + Sync)> = params.iter().map(|p| &**p).collect();
        let rows = self
            .client
            .query(&prepared, &params)
            .map_err(|e| self.told(&e))?;
        rows.iter()
            .map(|row| {
                (0..row.len())
                    .map(|i| row.try_get::<_, Option<String>>(i))
                    .collect::<Result<Vec<_>, _>>()
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    fn execute(&mut self, statement: &str, params: &[Value]) -> Result<u64, String> {
        let prepared = self.client.prepare(statement).map_err(|e| self.told(&e))?;
        let params = typed(prepared.params(), params)?;
        let params: Vec<&(dyn ToSql + Sync)> = params.iter().map(|p| &**p).collect();
        self.client
            .execute(&prepared, &params)
            .map_err(|e| self.told(&e))
    }

    /// The session starts read only (`READ_ONLY`): a save's transaction says READ WRITE for itself.
    fn transaction(&mut self, step: Txn) -> Result<(), String> {
        let text = match step {
            Txn::Begin => "START TRANSACTION READ WRITE",
            Txn::Read => "START TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY",
            Txn::Commit => "COMMIT",
            Txn::Rollback => "ROLLBACK",
        };
        self.client.batch_execute(text).map_err(|e| self.told(&e))
    }

    fn gone(&self) -> bool {
        self.gone
    }
}

/// `params` as the prepared statement's parameter types take them: PostgreSQL converts nothing itself, so a whole number
/// goes as the column's own width and is refused when it does not fit; a type the studio does not send is refused.
fn typed(types: &[Type], params: &[Value]) -> Result<Vec<Box<dyn ToSql + Sync>>, String> {
    if types.len() != params.len() {
        return Err(format!(
            "the statement takes {} values, {} were given",
            types.len(),
            params.len()
        ));
    }
    let fits = |n: i64, ty: &Type| format!("{n} does not fit a {} column", ty.name());
    types
        .iter()
        .zip(params)
        .map(|(ty, value)| -> Result<Box<dyn ToSql + Sync>, String> {
            let text = [Type::TEXT, Type::VARCHAR, Type::BPCHAR, Type::NAME].contains(ty);
            Ok(match value {
                Value::Int(n) if *ty == Type::INT2 => {
                    Box::new(i16::try_from(*n).map_err(|_| fits(*n, ty))?)
                }
                Value::Int(n) if *ty == Type::INT4 => {
                    Box::new(i32::try_from(*n).map_err(|_| fits(*n, ty))?)
                }
                Value::Int(n) if *ty == Type::INT8 => Box::new(*n),
                Value::Int(n) if text => Box::new(n.to_string()),
                Value::Text(t) if text => Box::new(t.clone()),
                Value::Null if *ty == Type::INT2 => Box::new(None::<i16>),
                Value::Null if *ty == Type::INT4 => Box::new(None::<i32>),
                Value::Null if *ty == Type::INT8 => Box::new(None::<i64>),
                Value::Null if text => Box::new(None::<String>),
                _ => {
                    return Err(format!(
                        "a value for a {} column is not sent by the studio",
                        ty.name()
                    ));
                }
            })
        })
        .collect()
}
