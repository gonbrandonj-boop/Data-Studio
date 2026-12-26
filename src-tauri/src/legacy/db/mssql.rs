//! SQL Server through tiberius over TCP, on a tokio runtime of the connection's own: signed in with a
//! SQL user and its password, or with Windows (no password the studio holds). Every byte is encrypted; the certificate
//! SQL Server makes for itself is accepted only from an address on this PC. Each step, reaching the server,
//! signing in and reading the catalog, ends within 15 seconds.

use std::time::Duration;

use tiberius::{AuthMethod, Client, Config, EncryptionLevel, ToSql};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use super::{CERTIFICATE, Failed, Link, NO_ENCRYPTION, Security, Stage, Txn, Value};
use crate::legacy::setup::Connection;

/// How long each step may take: reaching the server, signing in, reading the catalog.
const WAIT: Duration = Duration::from_secs(15);
/// SQL Server's error when the login cannot open the database asked for.
const NO_DATABASE: u32 = 4060;

pub(super) struct Mssql {
    // Declared first: dropped before the runtime that drives it.
    client: Client<Compat<TcpStream>>,
    runtime: tokio::runtime::Runtime,
    gone: bool,
}

/// The words when a statement is given up.
const NO_ANSWER: &str = "the database did not answer within 30 seconds";

/// From this class on, SQL Server ends the connection with its error.
const FATAL: u8 = 20;

/// Whether `error` says the connection itself is lost, not that the server refused a statement.
pub(super) fn lost(error: &tiberius::error::Error) -> bool {
    use tiberius::error::Error;
    match error {
        Error::Io { .. } | Error::Protocol(_) | Error::Tls(_) => true,
        Error::Server(told) => told.class() >= FATAL,
        _ => false,
    }
}

impl Mssql {
    /// A statement's answer in words, and whether the connection outlived it: the answer of one given up is still to
    /// come, so nothing else can be read on it.
    fn told<T>(
        &mut self,
        answer: Result<tiberius::Result<T>, tokio::time::error::Elapsed>,
    ) -> Result<T, String> {
        match answer {
            Ok(Ok(told)) => Ok(told),
            Ok(Err(e)) => {
                self.gone = lost(&e);
                Err(e.to_string())
            }
            Err(_) => {
                self.gone = true;
                Err(NO_ANSWER.into())
            }
        }
    }
}

/// The words when nothing listens at `connection`'s host and port: tiberius reaches SQL Server over TCP only.
pub(super) fn not_listening(connection: &Connection) -> String {
    format!(
        "SQL Server isn't listening on TCP at {}:{}: turn on TCP/IP for the instance in SQL Server Configuration \
         Manager, then give the port it listens on there (TCP/IP, IP Addresses, IPAll)",
        connection.host, connection.port
    )
}

pub(super) fn connect(
    connection: &Connection,
    password: Option<&str>,
    security: Security,
) -> Result<Box<dyn Link>, Failed> {
    let reach = |words: String| (Stage::Connect, words);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| reach(format!("the connection could not start: {e}")))?;
    let mut config = Config::new();
    config.host(&connection.host);
    config.port(connection.port);
    config.database(&connection.database);
    config.application_name(crate::edition::NAME);
    // Encrypted unless "Connect without encryption" was ticked for this Connect; then the certificate of a server
    // that encrypts anyway is not checked either.
    config.encryption(match security {
        Security::Unencrypted => EncryptionLevel::NotSupported,
        _ => EncryptionLevel::Required,
    });
    if security != Security::Checked {
        config.trust_cert();
    }
    config.authentication(match password {
        #[cfg(windows)]
        None => AuthMethod::Integrated,
        #[cfg(not(windows))]
        None => {
            return Err(reach(
                "signing in with the Windows account needs Windows: sign in with a SQL Server user and its password"
                    .to_owned(),
            ));
        }
        Some(password) => AuthMethod::sql_server(&connection.user, password),
    });
    let place = format!("{}:{}", connection.host, connection.port);
    let client = runtime.block_on(async {
        let tcp = match tokio::time::timeout(
            WAIT,
            TcpStream::connect((connection.host.as_str(), connection.port)),
        )
        .await
        {
            Err(_) => return Err(reach(format!("{place} did not answer within 15 seconds"))),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                return Err(reach(not_listening(connection)));
            }
            Ok(Err(e)) => return Err(reach(format!("{place} cannot be reached: {e}"))),
            Ok(Ok(tcp)) => tcp,
        };
        tcp.set_nodelay(true)
            .map_err(|e| reach(format!("{place} cannot be reached: {e}")))?;
        // By the address connected to, not the name typed: elsewhere, Windows checks the certificate.
        if tcp.peer_addr().is_ok_and(|peer| peer.ip().is_loopback()) {
            config.trust_cert();
        }
        match tokio::time::timeout(WAIT, Client::connect(config, tcp.compat_write())).await {
            Err(_) => Err((
                Stage::SignIn,
                format!("{place} did not finish signing in within 15 seconds"),
            )),
            Ok(Err(e)) => Err(failed(&e, &place)),
            Ok(Ok(client)) => Ok(client),
        }
    })?;
    Ok(Box::new(Mssql {
        client,
        runtime,
        gone: false,
    }))
}

/// Where a failed sign-in stopped, in words: the server's error number says whether it was the database.
pub(super) fn failed(error: &tiberius::error::Error, place: &str) -> Failed {
    match error {
        tiberius::error::Error::Tls(words) if super::certificate_refused(words) => {
            return (Stage::Certificate, CERTIFICATE.into());
        }
        // A server that declines the encryption required (tiberius's words).
        tiberius::error::Error::Protocol(words) if words.contains("requested encryption level") => {
            return (Stage::NoEncryption, NO_ENCRYPTION.into());
        }
        _ => {}
    }
    let stage = match error.code() {
        Some(NO_DATABASE) => Stage::Database,
        Some(_) => Stage::SignIn,
        None => Stage::Connect,
    };
    (stage, format!("SQL Server at {place} refused: {error}"))
}

impl Link for Mssql {
    fn tables(&mut self) -> Result<Vec<(String, String)>, String> {
        let Self {
            client, runtime, ..
        } = self;
        // Tables and views, less those SQL Server marks as its own (an old database's `dtproperties`, as SSMS shows it).
        // The time limit is made inside the runtime: its timer needs the runtime's clock.
        let listed = runtime.block_on(async {
            tokio::time::timeout(WAIT, async {
            client
                .simple_query(
                        "SELECT s.name, o.name FROM sys.objects o JOIN sys.schemas s ON s.schema_id = o.schema_id \
                         WHERE o.type IN ('U', 'V') AND o.is_ms_shipped = 0",
                    )
                    .await?
                    .into_first_result()
                    .await?
                    .iter()
                    .map(|row| {
                        let text = |i: usize| {
                            row.try_get::<&str, _>(i)
                                .map(|t| t.unwrap_or_default().to_owned())
                        };
                        Ok((text(0)?, text(1)?))
                    })
                    .collect::<tiberius::Result<Vec<_>>>()
            })
            .await
        });
        match listed {
            Err(_) => Err("the database's tables were not listed within 15 seconds".into()),
            Ok(Err(e)) => Err(format!("the database's tables could not be listed: {e}")),
            Ok(Ok(tables)) => Ok(tables),
        }
    }

    fn query(
        &mut self,
        statement: &str,
        params: &[Value],
    ) -> Result<Vec<Vec<Option<String>>>, String> {
        let Self {
            client, runtime, ..
        } = self;
        let params = sent(params);
        let params: Vec<&dyn ToSql> = params.iter().map(|p| p as &dyn ToSql).collect();
        let read = runtime.block_on(async {
            tokio::time::timeout(STATEMENT, async {
                let rows = client
                    .query(statement, &params)
                    .await?
                    .into_first_result()
                    .await?;
                rows.iter()
                    .map(|row| {
                        (0..row.len())
                            .map(|i| Ok(row.try_get::<&str, _>(i)?.map(str::to_owned)))
                            .collect::<tiberius::Result<Vec<_>>>()
                    })
                    .collect::<tiberius::Result<Vec<_>>>()
            })
            .await
        });
        self.told(read)
    }

    fn execute(&mut self, statement: &str, params: &[Value]) -> Result<u64, String> {
        let Self {
            client, runtime, ..
        } = self;
        let params = sent(params);
        let params: Vec<&dyn ToSql> = params.iter().map(|p| p as &dyn ToSql).collect();
        let done = runtime.block_on(async {
            tokio::time::timeout(STATEMENT, client.execute(statement, &params)).await
        });
        self.told(done).map(|d| d.total())
    }

    /// As batches of their own: `execute` sends its statement through sp_executesql, which may not leave a transaction
    /// open behind it (SQL Server's error 266).
    fn transaction(&mut self, step: Txn) -> Result<(), String> {
        let Self {
            client, runtime, ..
        } = self;
        let text = match step {
            Txn::Read => return Ok(()),
            Txn::Begin => "SET XACT_ABORT ON; BEGIN TRANSACTION",
            Txn::Commit => "COMMIT TRANSACTION",
            Txn::Rollback => "IF @@TRANCOUNT > 0 ROLLBACK TRANSACTION",
        };
        let done = runtime.block_on(async {
            tokio::time::timeout(STATEMENT, async {
                client.simple_query(text).await?.into_results().await
            })
            .await
        });
        self.told(done).map(drop)
    }

    fn gone(&self) -> bool {
        self.gone
    }
}

/// How long one statement may take.
const STATEMENT: Duration = Duration::from_secs(30);

/// A parameter as tiberius sends it: a whole number as `bigint`, text as `nvarchar`, NULL as an `nvarchar` without a
/// value; SQL Server converts each to its column's type, refusing what does not fit.
enum Sent {
    Int(i64),
    Text(String),
    Null,
}

fn sent(params: &[Value]) -> Vec<Sent> {
    params
        .iter()
        .map(|v| match v {
            Value::Int(n) => Sent::Int(*n),
            Value::Text(t) => Sent::Text(t.clone()),
            Value::Null => Sent::Null,
        })
        .collect()
}

impl ToSql for Sent {
    fn to_sql(&self) -> tiberius::ColumnData<'_> {
        match self {
            Sent::Int(n) => tiberius::ColumnData::I64(Some(*n)),
            Sent::Text(t) => tiberius::ColumnData::String(Some(t.as_str().into())),
            Sent::Null => tiberius::ColumnData::String(None),
        }
    }
}
