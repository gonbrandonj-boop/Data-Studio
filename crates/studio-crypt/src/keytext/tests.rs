#![allow(clippy::unwrap_used, clippy::expect_used, clippy::type_complexity)]

use super::*;

const KEY: [u8; 4] = [0x12, 0x34, 0xab, 0xcd];

fn rd(form: KeyForm, text: &[u8]) -> Result<Vec<u8>> {
    read(&form, text, 64).map(|k| k.to_vec())
}

#[test]
fn raw_and_text() {
    assert_eq!(rd(KeyForm::Raw, b" ab\n").unwrap(), b" ab\n");
    assert_eq!(
        rd(KeyForm::Text, b"\xEF\xBB\xBF  secret key\r\n").unwrap(),
        b"secret key"
    );
    assert!(matches!(
        rd(KeyForm::Text, b" \r\n"),
        Err(CryptError::Data(_))
    ));
    assert!(matches!(rd(KeyForm::Raw, b""), Err(CryptError::Data(_))));
}

#[test]
fn hex_forms() {
    for text in [
        &b"1234abcd"[..],
        b"0x1234ABCD",
        b"12 34 ab cd\n",
        b"12:34:AB:cd",
        b"12-34\r\nab-cd",
        b"0X12 34abcd",
    ] {
        assert_eq!(rd(KeyForm::Hex, text).unwrap(), KEY, "{text:?}");
    }
    for bad in [&b"123"[..], b"12g4", b"0x", b"12 0x34"] {
        assert!(
            matches!(rd(KeyForm::Hex, bad), Err(CryptError::Data(_))),
            "{bad:?}"
        );
    }
}

/// Base64 of 0x12 0x34 0xab 0xcd is "EjSrzQ==" (RFC 4648 alphabet); URL-safe is the same here, so also a value with
/// '+' and '/' in it: 0xfb 0xff 0xbf → "+/+/" standard, "-_-_" URL-safe.
#[test]
fn base64_forms() {
    for text in [&b"EjSrzQ=="[..], b"EjSrzQ", b"EjSr\r\n zQ==\n"] {
        assert_eq!(rd(KeyForm::Base64, text).unwrap(), KEY, "{text:?}");
    }
    assert_eq!(rd(KeyForm::Base64, b"+/+/").unwrap(), [0xfb, 0xff, 0xbf]);
    assert_eq!(rd(KeyForm::Base64, b"-_-_").unwrap(), [0xfb, 0xff, 0xbf]);
    for bad in [&b"E"[..], b"Ej*r", b"EjS=rzQ"] {
        assert!(
            matches!(rd(KeyForm::Base64, bad), Err(CryptError::Data(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn zero_x_lists() {
    for text in [
        &b"0x12, 0x34, 0xab, 0xCD"[..],
        b"{0x12,0x34,0xAB,0xcd}",
        b"unsigned char key[4] = {\n  0x12, 0x34,\n  0xab, 0xcd,\n};\n",
        b"0x12 0x34 0xab 0xcd",
    ] {
        assert_eq!(rd(KeyForm::ZeroXList, text).unwrap(), KEY, "{text:?}");
    }
    assert_eq!(rd(KeyForm::ZeroXList, b"{0x1, 0xA}").unwrap(), [1, 10]);
    for bad in [&b"12, 34"[..], b"0x123", b"{0x12", b"0x12}", b"0xzz", b"{}"] {
        assert!(
            matches!(rd(KeyForm::ZeroXList, bad), Err(CryptError::Data(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn pem_any_label() {
    let pem = b"-----BEGIN SOME KEY-----\nEjSrzQ==\n-----END SOME KEY-----\n";
    assert_eq!(rd(KeyForm::Pem, pem).unwrap(), KEY);
    assert!(matches!(
        rd(KeyForm::Pem, b"-----BEGIN A-----\nEjSrzQ==\n"),
        Err(CryptError::Data(_))
    ));
}

#[test]
fn passwords() {
    let cp = |s: &str| TextEncoding::CodePage(s.into());
    let pw = |enc: TextEncoding, text: &[u8]| rd(KeyForm::Password { encoding: enc }, text);
    assert_eq!(
        pw(TextEncoding::Utf8, "pässword \r\n".as_bytes()).unwrap(),
        "pässword ".as_bytes()
    );
    assert_eq!(pw(TextEncoding::Utf16Le, b"ab\n").unwrap(), b"a\0b\0");
    assert_eq!(pw(TextEncoding::Utf16Be, b"ab").unwrap(), b"\0a\0b");
    // A UTF-16LE file with a BOM is read as UTF-16.
    assert_eq!(pw(TextEncoding::Utf8, b"\xFF\xFEa\0b\0").unwrap(), b"ab");
    // windows-1252 writes ä as 0xE4; EUC-KR (cp949) writes 가 (U+AC00) as B0 A1; Shift_JIS writes あ as 82 A0.
    assert_eq!(pw(cp("windows-1252"), "ä".as_bytes()).unwrap(), [0xE4]);
    assert_eq!(pw(cp("euc-kr"), "가".as_bytes()).unwrap(), [0xB0, 0xA1]);
    assert_eq!(pw(cp("shift_jis"), "あ".as_bytes()).unwrap(), [0x82, 0xA0]);
    assert!(matches!(
        pw(cp("windows-1252"), "가".as_bytes()),
        Err(CryptError::Data(_))
    ));
    assert!(matches!(
        pw(cp("no-such-encoding"), b"a"),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pw(cp("utf-16le"), b"a"),
        Err(CryptError::Param(_))
    ));
    assert!(matches!(
        pw(TextEncoding::Utf8, b"\xFF\xFF"),
        Err(CryptError::Data(_))
    ));
}

#[test]
fn length_cap() {
    assert_eq!(read(&KeyForm::Raw, &[1; 64], 64).unwrap().len(), 64);
    assert_eq!(
        read(&KeyForm::Raw, &[1; 65], 64),
        Err(CryptError::TooLarge(64))
    );
}

#[test]
fn errors_never_quote_the_key() {
    let secret = "zz*SECRET*zz";
    for form in [
        KeyForm::Hex,
        KeyForm::Base64,
        KeyForm::ZeroXList,
        KeyForm::Pem,
    ] {
        let msg = read(&form, secret.as_bytes(), 64).unwrap_err().to_string();
        assert!(!msg.contains("SECRET"), "{msg}");
    }
    let msg = read(
        &KeyForm::Password {
            encoding: TextEncoding::CodePage("windows-1252".into()),
        },
        "SECRET가".as_bytes(),
        64,
    )
    .unwrap_err()
    .to_string();
    assert!(!msg.contains("SECRET"), "{msg}");
}

#[test]
fn secret_bytes_serde_and_debug() {
    let s = SecretBytes::new(&KEY).unwrap();
    assert_eq!(format!("{s:?}"), "SecretBytes(4 bytes)");
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(json, r#""1234abcd""#);
    assert_eq!(serde_json::from_str::<SecretBytes>(&json).unwrap(), s);
    assert!(serde_json::from_str::<SecretBytes>(r#""""#).is_err());
    assert!(
        serde_json::from_str::<SecretBytes>(&format!("\"{}\"", "00".repeat(MAX_KEY_BYTES + 1)))
            .is_err()
    );
    assert!(SecretBytes::new(&[]).is_err());
}

#[test]
fn serde_forms() {
    let form = KeyForm::Password {
        encoding: TextEncoding::CodePage("euc-kr".into()),
    };
    let json = serde_json::to_string(&form).unwrap();
    assert_eq!(
        json,
        r#"{"kind":"password","encoding":{"codePage":"euc-kr"}}"#
    );
    assert_eq!(serde_json::from_str::<KeyForm>(&json).unwrap(), form);
    assert_eq!(
        serde_json::to_string(&KeyForm::ZeroXList).unwrap(),
        r#"{"kind":"zeroXList"}"#
    );
    assert_eq!(
        serde_json::to_string(&TextEncoding::Utf16Le).unwrap(),
        r#""utf16Le""#
    );
    assert!(
        serde_json::from_str::<KeyForm>(r#"{"kind":"password","encoding":"utf8","extra":1}"#)
            .is_err()
    );
}
