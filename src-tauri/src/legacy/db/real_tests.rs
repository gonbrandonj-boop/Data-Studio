//! Real SQL Server check, opt-in: `STUDIO_LEGACY_MSSQL` = `host:port` of a throwaway
//! copy (set for the run only). Windows sign-in, the database `PS_GameDefs_Test` only, its catalog only: no row read,
//! nothing written. Unset: skipped.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::legacy::setup::{Connection, Engine};

/// The one database this test may open.
const COPY: &str = "PS_GameDefs_Test";

#[test]
fn the_owners_sql_server_copy_connects_read_only_with_windows_sign_in() {
    let Some(place) = std::env::var_os("STUDIO_LEGACY_MSSQL") else {
        eprintln!("STUDIO_LEGACY_MSSQL is not set: the real SQL Server check is skipped");
        return;
    };
    let place = place.to_string_lossy().into_owned();
    let (host, port) = place
        .rsplit_once(':')
        .expect("STUDIO_LEGACY_MSSQL is host:port");
    let connection = Connection {
        engine: Engine::SqlServer,
        host: host.into(),
        port: port.parse().expect("a port number"),
        database: COPY.into(),
        user: String::new(),
    };
    super::checked(&connection, None).unwrap();
    let mut link = match super::mssql::connect(&connection, None, super::Security::Checked) {
        Ok(link) => link,
        Err((_, words)) if words == super::mssql::not_listening(&connection) => {
            panic!("TCP is off: {words}")
        }
        Err((stage, words)) => panic!("{stage:?}: {words}"),
    };
    let catalog = link.tables().unwrap();
    let (schema, tables) = super::old_server(COPY, &catalog).unwrap();
    eprintln!("{COPY}: schema {schema}, tables {tables:?}");
    assert_eq!(schema, "dbo");
    let mut expected = [
        "BaseItemsDefs",
        "ExpDefs",
        "Items",
        "MobItems",
        "Mobs",
        "ProductList",
        "Skills",
        "StatusDefs",
    ];
    expected.sort_by_key(|t| t.to_lowercase());
    assert_eq!(tables, expected, "the copy holds these 8");
}
