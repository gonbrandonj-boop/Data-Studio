//! A database elsewhere. A remote address connects, encrypted and its certificate
//! checked by Windows; nothing of the sign-in is sent before the encryption is settled; a refused certificate and a
//! server with no encryption each say so in their own words; and the choice made after such a refusal is never kept.
//! Nothing remote is real here: the servers are fakes on this PC, taken for remote ones.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::thread::JoinHandle;
use std::time::Duration;

use super::tests::{
    ONE, SECRET, fake, files, holds, old_server, opened, pg, run, run_with, sql_user,
};
use super::{
    CERTIFICATE, Connector, Failed, Link, NO_ENCRYPTION, Security, Stage, certificate_refused,
    disconnect,
};
use crate::legacy::setup::{Connection, setup_of};

/// PostgreSQL's request for an encrypted connection: 8 bytes, the length then this code.
const SSL_REQUEST: u32 = 80_877_103;
/// AuthenticationCleartextPassword: the password asked for in the clear.
const ASK_IN_CLEAR: [u8; 9] = [b'R', 0, 0, 0, 8, 0, 0, 0, 3];

/// A fake PostgreSQL on this PC: it answers a request for encryption with `answer` (`N`: none), asks for the password in
/// the clear once anything else comes, and ends at the next. Gives back every byte it got.
fn fake_server(answer: u8) -> (u16, JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let serving = std::thread::spawn(move || {
        let (mut peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let (mut got, mut buf, mut asked) = (Vec::new(), [0u8; 4096], false);
        while let Ok(n @ 1..) = peer.read(&mut buf) {
            got.extend_from_slice(&buf[..n]);
            if got.len() == 8 && got[4..8] == SSL_REQUEST.to_be_bytes() {
                let _ = peer.write_all(&[answer]);
            } else if asked {
                break;
            } else {
                asked = true;
                let _ = peer.write_all(&ASK_IN_CLEAR);
            }
        }
        got
    });
    (port, serving)
}

/// A remote address is no longer refused: its addresses are taken as they are (a TEST-NET one, never reached here).
#[test]
fn a_remote_address_is_no_longer_refused() {
    let elsewhere = Connection {
        host: "192.0.2.10".into(),
        ..pg()
    };
    let found = super::postgres::addresses(&elsewhere, "192.0.2.10:5432").unwrap();
    assert_eq!(found, [IpAddr::V4(Ipv4Addr::new(192, 0, 2, 10))]);
    let here = Connection {
        host: "127.0.0.1".into(),
        ..pg()
    };
    let found = super::postgres::addresses(&here, "127.0.0.1:5432").unwrap();
    assert!(found.iter().all(IpAddr::is_loopback));
}

/// To a PostgreSQL elsewhere, nothing of the sign-in (not the password, not even the database's name) is sent before
/// the encryption is settled: a server with none is refused in its own words, a failed handshake stops there. With
/// "Connect without encryption" ticked, the sign-in goes in the clear, as the dialog warns.
#[test]
fn nothing_of_the_sign_in_is_sent_before_the_encryption_is_settled() {
    let at = |port| Connection {
        host: "127.0.0.1".into(),
        port,
        ..pg()
    };
    let here = [IpAddr::V4(Ipv4Addr::LOCALHOST)];
    let connect = |port, security| {
        super::postgres::connect_to(&at(port), Some(SECRET), security, &here, true)
            .err()
            .unwrap()
    };

    let (port, serving) = fake_server(b'N');
    let (stage, words) = connect(port, Security::Checked);
    let got = serving.join().unwrap();
    assert_eq!(
        (stage, words.as_str()),
        (Stage::NoEncryption, NO_ENCRYPTION)
    );
    assert!(
        !holds(&got, SECRET) && !holds(&got, "ps_gamedefs_test"),
        "{got:?}"
    );

    let (port, serving) = fake_server(b'S');
    let (stage, _) = connect(port, Security::Checked);
    let got = serving.join().unwrap();
    assert_eq!(
        stage,
        Stage::Connect,
        "the handshake failed, not a certificate"
    );
    assert!(!holds(&got, SECRET) && !holds(&got, "ps_gamedefs_test"));

    let (port, serving) = fake_server(b'N');
    let _ = connect(port, Security::Unencrypted);
    let got = serving.join().unwrap();
    assert!(holds(&got, "ps_gamedefs_test"), "ticked: in the clear");
}

/// Windows' certificate errors, by their codes, and a server that declines encryption each give their own fixed words;
/// so does a Connect refused so, even when the password is one of those words. The dialog offers its choice by them.
#[test]
fn a_refused_certificate_and_no_encryption_each_have_their_own_words() {
    fn untrusted(_: &Connection, _: Option<&str>, _: Security) -> Result<Box<dyn Link>, Failed> {
        Err((Stage::Certificate, CERTIFICATE.into()))
    }
    fn plain(_: &Connection, _: Option<&str>, _: Security) -> Result<Box<dyn Link>, Failed> {
        Err((Stage::NoEncryption, NO_ENCRYPTION.into()))
    }
    // An untrusted or self-made root, another name, schannel's own untrusted root.
    for code in ["-2146762487", "-2146762481", "-2146893019"] {
        let text = format!("A certificate was not accepted. (os error {code})");
        assert!(certificate_refused(&text), "{text}");
        let (stage, words) = super::mssql::failed(&tiberius::error::Error::Tls(text), "far:1433");
        assert_eq!((stage, words.as_str()), (Stage::Certificate, CERTIFICATE));
    }
    let garbled = "The message received was unexpected or badly formatted. (os error -2146893018)";
    assert!(!certificate_refused(garbled));
    let declined = tiberius::error::Error::Protocol(
        "Server does not allow the requested encryption level.".into(),
    );
    let (stage, words) = super::mssql::failed(&declined, "far:1433");
    assert_eq!(
        (stage, words.as_str()),
        (Stage::NoEncryption, NO_ENCRYPTION)
    );

    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let refusals: [(Connector, Stage, &str); 2] = [
        (untrusted, Stage::Certificate, CERTIFICATE),
        (plain, Stage::NoEncryption, NO_ENCRYPTION),
    ];
    for (connector, stage, fixed) in refusals {
        for password in [SECRET, "certificate", "Encryption"] {
            let (ended, _, _) = run(&state, id, sql_user(), Some(password), connector, vec![]);
            let words = ended.unwrap_err().message;
            assert_eq!(words, stage.hidden());
            assert!(words.starts_with(fixed), "{words}");
        }
    }
}

/// The choice made after a refusal goes with that Connect only: said in its words, never in the setup, its file or the
/// view; the next Connect, without it, is checked by Windows again.
#[test]
fn the_choice_is_never_kept_and_each_connect_asks_again() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for (name, security) in [
        ("\"checked\"", Security::Checked),
        ("\"trustCertificate\"", Security::TrustCertificate),
        ("\"unencrypted\"", Security::Unencrypted),
    ] {
        assert_eq!(serde_json::from_str::<Security>(name).unwrap(), security);
    }
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());

    let (ended, seen, log) = run_with(
        &state,
        id,
        sql_user(),
        Some(SECRET),
        fake,
        old_server(),
        Security::TrustCertificate,
    );
    let words = ended.unwrap().unwrap();
    assert!(
        words.contains("this server's own certificate") && words.contains("this Connect only"),
        "{words}"
    );
    assert!(log.contains("this Connect only"), "{log}");
    assert_eq!(
        seen.lock().unwrap().securities,
        [Security::TrustCertificate]
    );
    let view = serde_json::to_string(&setup_of(&state, id).unwrap())
        .unwrap()
        .to_lowercase();
    let kept: Vec<Vec<u8>> = files(dir.path())
        .into_iter()
        .filter(|f| f.ends_with("setup.json"))
        .map(|f| std::fs::read(f).unwrap().to_ascii_lowercase())
        .collect();
    assert_eq!(kept.len(), 1, "the connection is recorded");
    for word in ["trust", "certificate", "encrypt", "security"] {
        assert!(!view.contains(word), "the view: {view}");
        assert!(kept.iter().all(|bytes| !holds(bytes, word)), "setup.json");
    }
    disconnect(&state, id).unwrap();

    let (ended, seen, _) = run(&state, id, sql_user(), Some(SECRET), fake, old_server());
    assert!(!ended.unwrap().unwrap().contains("this Connect only"));
    assert_eq!(
        seen.lock().unwrap().securities,
        [Security::Checked],
        "asked again: Windows checks"
    );
    disconnect(&state, id).unwrap();
}
