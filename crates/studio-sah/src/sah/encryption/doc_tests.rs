//! A recipe file's layers each read and written back, its key steps, its checks and labels, and its JSON Schema.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_crypt::codec::{Codec, SizePrefix};
use studio_crypt::hash::HashId;
use studio_crypt::pad::Padding;

use super::super::recipe::{Range, Recipe};
use super::super::testing::recipe;
use super::super::text::{TextForm, TextKind};
use super::super::{Mode, Pos};
use super::*;

const KEY: [u8; 32] = [7; 32];

type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

fn ctx(roles: &[(String, Zeroizing<Vec<u8>>)]) -> Context<'_> {
    // Their bytewise and script layers' keys are test keys: their owner allows writing them.
    Context {
        scripts: true,
        ..Context::new(roles, "data.sah")
    }
    .with_key_writes(true)
}

fn key_role() -> Roles {
    vec![("key".into(), Zeroizing::new(KEY.to_vec()))]
}

impl RecipeDoc {
    /// What each layer keeps for a file written new: zero headers and trailers.
    fn new_kept(&self) -> Vec<Kept> {
        self.layers
            .iter()
            .map(super::super::layers::fresh)
            .collect()
    }
}

/// A file made by applying `doc`'s layers to `plain`, then read back, then written again with what reading kept.
fn round_trip(
    doc: &RecipeDoc,
    plain: &[u8],
    roles: &[(String, Zeroizing<Vec<u8>>)],
) -> (Vec<u8>, Opened) {
    doc.check()
        .unwrap_or_else(|e| panic!("{e}: {}", doc.to_json().unwrap()));
    let file = doc.encrypt(plain, &ctx(roles), &doc.new_kept()).unwrap();
    let opened = doc.decrypt(&file, &ctx(roles)).unwrap();
    assert_eq!(&opened.plain[..], plain, "{}", doc.words());
    let again = doc
        .encrypt(&opened.plain, &ctx(roles), &opened.kept)
        .unwrap();
    assert_eq!(&doc.decrypt(&again, &ctx(roles)).unwrap().plain[..], plain);
    // And its JSON reads as itself.
    assert_eq!(
        &RecipeDoc::from_json(doc.to_json().unwrap().as_bytes()).unwrap(),
        doc
    );
    (file, opened)
}

/// A studio-ABI script that passes its bytes through: kept to the fewest calls, as `studio_script`'s Rhai API for bytes
/// is to change.
/// A script that reads but cannot write back.
const READ_ONLY: &str = "fn decode(level) { output(archive_bytes(0, archive_len())); }";

const STUDIO_PASS: &str = "fn decode(level) { output(archive_bytes(0, archive_len())); }\nfn encode(level) { output(input_bytes(0, input_len())); }";

fn with_layers(layers: Vec<Layer>) -> RecipeDoc {
    RecipeDoc {
        layers,
        ..RecipeDoc::single(recipe(Mode::Ecb, |_| {}))
    }
}

fn cipher(recipe: Recipe, key: Vec<KeyStep>) -> Layer {
    Layer::Cipher {
        recipe,
        key,
        iv: Vec::new(),
        sbox: Vec::new(),
    }
}

fn ctr() -> Recipe {
    recipe(Mode::Ctr, |r| {
        r.header = 16;
        r.iv = Iv::At { pos: Pos::start(0) };
    })
}

fn text() -> Vec<u8> {
    b"SAH"
        .iter()
        .copied()
        .chain((0..3000u32).map(|i| (i * 7 % 13) as u8))
        .collect()
}

fn layered() -> RecipeDoc {
    let cbc = recipe(Mode::Cbc, |r| {
        r.header = 16;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.padded = true;
    });
    RecipeDoc {
        name: "layered".into(),
        roles: vec![Role { name: "master".into(), about: String::new(), form: RoleForm::Text }],
        layers: vec![
            cipher(
                cbc,
                vec![
                    KeyStep::Bytes { bytes: Bytes::Role { role: "master".into() } },
                    KeyStep::Append {
                        bytes: Bytes::Name {
                            prefix: "/".into(),
                            case: NameCase::Lower,
                            of: NameOf::Name,
                            encoding: studio_crypt::keytext::TextEncoding::Utf8,
                        },
                    },
                    KeyStep::Hash { hash: HashId::Sha256, before: Some(Bytes::Text { text: "v1".into() }), after: None },
                ],
            ),
            Layer::Reverse { bits: false },
            Layer::Xor { with: Bytes::Hex { hex: "a1b2c3".into() } },
            Layer::Codec { size: None, codec: CodecSpec::Name(CodecName::Zlib) },
            Layer::Script {
                source: "fn decode(level) { let b = archive_bytes(0, archive_len()); xor(b, 51); output(b); } fn encode(level) { let b = input_bytes(0, input_len()); xor(b, 51); output(b); }".into(),
                lang: ScriptLang::Rhai,
                roles: Vec::new(),
            },
        ],
        ..RecipeDoc::single(recipe(Mode::Ecb, |_| {}))
    }
}

fn master() -> Roles {
    vec![(
        "master".to_string(),
        Zeroizing::new(b"a passphrase".to_vec()),
    )]
}

#[test]
fn layers_read_and_write_back_and_survive_json() {
    let doc = layered();
    assert!(doc.writable());
    let plain: Vec<u8> = (0..5000u32).map(|i| (i % 97) as u8).collect();
    let (file, opened) = round_trip(&doc, &plain, &master());
    assert_ne!(file, plain);
    // Nothing keyed checks a CBC file: the open says so, and only the index reading whole can say more.
    assert_eq!(opened.verification, Verification::Unverified);
    assert_eq!(
        opened.verification.with_structure(true, doc.verify),
        Verification::VerifiedStructure
    );
    // Another file name makes another key.
    let roles = master();
    let other = Context {
        name: "data.saf",
        ..ctx(&roles)
    };
    assert!(doc.decrypt(&file, &other).is_err());
    // Its scripts are off until its owner turns them on.
    let off = Context::new(&roles, "data.sah");
    assert!(
        doc.decrypt(&file, &off)
            .unwrap_err()
            .contains("scripts are off")
    );
}

/// Every layer kind reads what it writes.
#[test]
fn every_layer_kind_round_trips() {
    let plain = text();
    let mut docs = vec![
        with_layers(vec![cipher(ctr(), Vec::new())]),
        with_layers(vec![Layer::Xor {
            with: Bytes::Text {
                text: "pattern".into(),
            },
        }]),
        with_layers(vec![Layer::Reverse { bits: false }]),
        with_layers(vec![Layer::Reverse { bits: true }]),
        with_layers(vec![Layer::Armor {
            text: TextForm {
                kind: TextKind::Base64,
                line: Some(76),
                crlf: true,
                final_break: true,
            },
        }]),
        with_layers(vec![Layer::Armor {
            text: TextForm {
                kind: TextKind::HexUpper,
                line: None,
                crlf: false,
                final_break: false,
            },
        }]),
        with_layers(vec![Layer::Group {
            layers: vec![
                Layer::Reverse { bits: false },
                Layer::Codec {
                    size: None,
                    codec: CodecSpec::Name(CodecName::Deflate),
                },
            ],
        }]),
        with_layers(vec![Layer::Script {
            source: STUDIO_PASS.into(),
            lang: ScriptLang::Rhai,
            roles: Vec::new(),
        }]),
    ];
    for codec in [
        Codec::Zlib { level: Some(9) },
        Codec::Deflate { level: None },
        Codec::Gzip { level: None },
        Codec::Lz4Frame,
        Codec::Lz4Block {
            size_prefix: SizePrefix::U32le,
        },
        Codec::Zstd { level: Some(3) },
        Codec::Lzma,
        Codec::Xz,
        Codec::Lzo1x {
            size_prefix: SizePrefix::U32be,
        },
        Codec::Snappy,
        Codec::SnappyFramed,
        Codec::Brotli { quality: Some(5) },
    ] {
        docs.push(with_layers(vec![Layer::Codec {
            size: None,
            codec: CodecSpec::Full(codec),
        }]));
    }
    for name in [
        CodecName::Zlib,
        CodecName::Deflate,
        CodecName::Zstd,
        CodecName::Lz4Frame,
        CodecName::Lz4Block,
    ] {
        docs.push(with_layers(vec![Layer::Codec {
            size: None,
            codec: CodecSpec::Name(name),
        }]));
    }
    for scheme in [
        Scheme::Xor,
        Scheme::Add,
        Scheme::Sub,
        Scheme::RotateLeft { bits: 3 },
        Scheme::RotateByKey,
        Scheme::XorChain { seed: 9 },
        Scheme::AddChain { seed: 1 },
        Scheme::Lcg {
            mul: 214_013,
            inc: 2_531_011,
            seed: 5,
            shift: 2,
        },
        Scheme::Xorshift32 { seed: 77 },
        Scheme::Mt19937 { seed: 5489 },
        Scheme::PositionXor,
    ] {
        let key = match scheme.keyed() {
            true => vec![
                KeyStep::Bytes {
                    bytes: Bytes::Role { role: "key".into() },
                },
                KeyStep::Take { from: 0, to: 13 },
            ],
            false => Vec::new(),
        };
        docs.push(with_layers(vec![Layer::Bytewise { scheme, key }]));
    }
    for order in [
        Order::Reverse,
        Order::Stride { step: 7 },
        Order::XorIndex { with: 5 },
        Order::Table {
            count: super::super::recipe::Int::le(4),
            entry: super::super::recipe::Int {
                width: 2,
                big_endian: true,
            },
        },
    ] {
        docs.push(with_layers(vec![Layer::Shuffle {
            block: 64,
            order,
            key: Vec::new(),
        }]));
    }
    let inner = || {
        vec![
            Layer::Xor {
                with: Bytes::Hex { hex: "5a".into() },
            },
            cipher(recipe(Mode::Ofb, |_| {}), Vec::new()),
        ]
    };
    for (ranges, joined) in [
        (Ranges::First { len: 100 }, false),
        (
            Ranges::Every {
                block: 512,
                len: 64,
                start: 4,
            },
            false,
        ),
        (
            Ranges::Every {
                block: 512,
                len: 64,
                start: 0,
            },
            true,
        ),
        (
            Ranges::List {
                ranges: vec![
                    Range {
                        from: Pos::start(10),
                        to: Pos::start(50),
                    },
                    Range {
                        from: Pos::end(40),
                        to: Pos::end(0),
                    },
                ],
            },
            false,
        ),
    ] {
        docs.push(with_layers(vec![Layer::Partial {
            ranges,
            joined,
            layers: inner(),
        }]));
    }
    docs.push(with_layers(vec![Layer::Partial {
        ranges: Ranges::From { pos: Pos::start(8) },
        joined: false,
        layers: vec![
            Layer::Codec {
                size: None,
                codec: CodecSpec::Name(CodecName::Zlib),
            },
            cipher(ctr(), Vec::new()),
        ],
    }]));
    for doc in &docs {
        let (file, _) = round_trip(doc, &plain, &key_role());
        let passes =
            matches!(&doc.layers[0], Layer::Script { source, .. } if source == STUDIO_PASS);
        assert_eq!(file == plain, passes, "{}", doc.words());
    }
    // A shuffle's table read is kept while the block count is.
    let doc = docs
        .iter()
        .find(|d| {
            matches!(
                d.layers[0],
                Layer::Shuffle {
                    order: Order::Table { .. },
                    ..
                }
            )
        })
        .unwrap();
    let mut file = doc
        .encrypt(&plain, &ctx(&key_role()), &doc.new_kept())
        .unwrap();
    // Swap the first two stored blocks and their table entries: another order, as valid.
    let n = plain.len() / 64;
    let at = 4 + 2 * n;
    let (a, b) = (file[at..at + 64].to_vec(), file[at + 64..at + 128].to_vec());
    file[at..at + 64].copy_from_slice(&b);
    file[at + 64..at + 128].copy_from_slice(&a);
    file.swap(4, 6);
    file.swap(5, 7);
    let opened = doc.decrypt(&file, &ctx(&key_role())).unwrap();
    assert_eq!(&opened.plain[..], &plain[..]);
    assert_eq!(
        doc.encrypt(&plain, &ctx(&key_role()), &opened.kept)
            .unwrap(),
        file
    );
}

/// A cipher layer in every mode, the stream ciphers and a padding of each kind, as recipe files.
#[test]
fn cipher_layers_in_any_mode_and_cipher_round_trip_and_tags_verify() {
    let plain = text();
    let gcm = recipe(Mode::Gcm, |r| {
        r.header = 12;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.tag = Some(Pos::end(16));
        r.trailer = 16;
    });
    let (_, opened) = round_trip(
        &with_layers(vec![cipher(gcm, Vec::new())]),
        &plain,
        &key_role(),
    );
    assert_eq!(opened.verification, Verification::VerifiedTag);
    let chacha = Recipe {
        mode: Mode::Stream,
        stream: Some(super::super::recipe::StreamSpec::ChaCha20Poly1305),
        header: 12,
        iv: Iv::At { pos: Pos::start(0) },
        tag: Some(Pos::end(16)),
        trailer: 16,
        ..Recipe::default()
    };
    let doc = RecipeDoc {
        verify: Verify::Tag,
        ..with_layers(vec![cipher(chacha, Vec::new())])
    };
    let (file, opened) = round_trip(&doc, &plain, &key_role());
    assert_eq!(opened.verification, Verification::VerifiedTag);
    let wrong = vec![("key".to_string(), Zeroizing::new(vec![8u8; 32]))];
    assert!(doc.decrypt(&file, &ctx(&wrong)).is_err());
    let camellia = Recipe {
        mode: Mode::Cbc,
        cipher: studio_crypt::block::BlockSpec::new(studio_crypt::block::CipherId::Camellia),
        padding: Some(Padding::Iso7816),
        header: 16,
        iv: Iv::At { pos: Pos::start(0) },
        ..Recipe::default()
    };
    round_trip(
        &with_layers(vec![cipher(camellia, Vec::new())]),
        &plain,
        &key_role(),
    );
}

/// An AES S-box from a key file: the layer opens only with it.
#[test]
fn an_sbox_from_a_role_keys_the_cipher() {
    let mut sbox: Vec<u8> = (0..=255u8).collect();
    sbox.rotate_left(17);
    let roles = vec![
        ("key".to_string(), Zeroizing::new(KEY.to_vec())),
        ("sbox".to_string(), Zeroizing::new(sbox.clone())),
    ];
    let doc = RecipeDoc {
        roles: vec![
            Role {
                name: "key".into(),
                about: String::new(),
                form: RoleForm::Raw,
            },
            Role {
                name: "sbox".into(),
                about: String::new(),
                form: RoleForm::Raw,
            },
        ],
        layers: vec![Layer::Cipher {
            recipe: ctr(),
            key: Vec::new(),
            iv: Vec::new(),
            sbox: vec![KeyStep::Bytes {
                bytes: Bytes::Role {
                    role: "sbox".into(),
                },
            }],
        }],
        ..RecipeDoc::single(ctr())
    };
    let (file, _) = round_trip(&doc, &text(), &roles);
    let plain_aes = with_layers(vec![cipher(ctr(), Vec::new())]);
    assert_ne!(
        plain_aes.decrypt(&file, &ctx(&roles)).unwrap().plain[..],
        text()[..]
    );
    // Not a permutation, or not 256 bytes: refused.
    let bad = vec![
        roles[0].clone(),
        ("sbox".to_string(), Zeroizing::new(vec![0u8; 256])),
    ];
    assert!(doc.decrypt(&file, &ctx(&bad)).is_err());
    let short = vec![
        roles[0].clone(),
        ("sbox".to_string(), Zeroizing::new(vec![0u8; 16])),
    ];
    assert!(doc.decrypt(&file, &ctx(&short)).is_err());
}

/// A salt the key steps read from the header is made anew with each save, unless pinned.
#[test]
fn salts_read_from_the_file_are_made_anew_unless_pinned() {
    let plain = text();
    let salted = |pin| {
        with_layers(vec![cipher(
            recipe(Mode::Ctr, |r| {
                r.header = 32;
                r.iv = Iv::At { pos: Pos::start(0) };
            }),
            vec![
                KeyStep::Bytes {
                    bytes: Bytes::Role { role: "key".into() },
                },
                KeyStep::Hkdf {
                    hash: HashId::Sha512,
                    salt: Some(Bytes::File {
                        pos: Pos::start(16),
                        len: 16,
                        pin,
                    }),
                    info: Some(Bytes::Text { text: "sah".into() }),
                    len: 32,
                },
            ],
        )])
    };
    for pin in [false, true] {
        let doc = salted(pin);
        let (file, opened) = round_trip(&doc, &plain, &key_role());
        let again = doc
            .encrypt(&plain, &ctx(&key_role()), &opened.kept)
            .unwrap();
        assert_eq!(file[16..32] == again[16..32], pin, "pin {pin}");
        assert_ne!(file[..16], again[..16], "a new nonce each save");
    }
}

#[test]
fn a_fingerprint_verifies_and_is_written_again() {
    let roles = key_role();
    let doc = RecipeDoc {
        fingerprint: Some(Fingerprint {
            hash: FingerprintHash::HmacSha256,
            key: Vec::new(),
            role: "key".into(),
            message: Bytes::Text { text: "sah".into() },
            len: 16,
            at: Pos::start(16),
        }),
        ..with_layers(vec![cipher(
            recipe(Mode::Ctr, |r| {
                r.header = 32;
                r.iv = Iv::At { pos: Pos::start(0) };
            }),
            Vec::new(),
        )])
    };
    let (file, opened) = round_trip(&doc, &text(), &roles);
    assert_eq!(opened.verification, Verification::KeyMatched);
    assert!(!opened.verification.verified());
    assert_eq!(doc.key_fits(&file, &ctx(&roles)).unwrap(), Some(true));
    let wrong = vec![("key".to_string(), Zeroizing::new(vec![1u8; 32]))];
    assert!(
        doc.decrypt(&file, &ctx(&wrong))
            .unwrap_err()
            .contains("another key")
    );
    // Over the role's raw bytes, a text passphrase: matched all the same, and the note says what it costs.
    assert!(
        doc.notes()
            .iter()
            .any(|n| n.contains("makes passwords quicker to guess"))
    );
    // A format's own computation, all of it stated: SHA-1 of the key its steps make, then the message, 8 bytes.
    let mut sha1 = doc.clone();
    sha1.fingerprint = Some(Fingerprint {
        hash: FingerprintHash::Sha1,
        key: vec![
            KeyStep::Bytes {
                bytes: Bytes::Role { role: "key".into() },
            },
            KeyStep::Hash {
                hash: HashId::Sha256,
                before: None,
                after: None,
            },
        ],
        len: 8,
        ..doc.fingerprint.clone().unwrap()
    });
    sha1.check().unwrap();
    let (file, opened) = round_trip(&sha1, &text(), &roles);
    assert_eq!(opened.verification, Verification::KeyMatched);
    let mut want = studio_crypt::hash::digest(HashId::Sha256, &[&[7u8; 32][..]]);
    want.extend_from_slice(b"sah");
    let want = studio_crypt::hash::digest(HashId::Sha1, &[&want[..]]);
    assert_eq!(&file[16..24], &want[..8]);
    // A hash is no slow derivation: still noted.
    assert!(
        sha1.notes()
            .iter()
            .any(|n| n.contains("makes passwords quicker to guess"))
    );
}

#[test]
fn every_codec_and_key_step_round_trips() {
    let plain = text();
    let steps = [
        vec![
            KeyStep::Bytes {
                bytes: Bytes::Role { role: "key".into() },
            },
            KeyStep::Hkdf {
                hash: HashId::Sha256,
                salt: Some(Bytes::File {
                    pos: Pos::start(0),
                    len: 8,
                    pin: false,
                }),
                info: Some(Bytes::Text { text: "sah".into() }),
                len: 32,
            },
        ],
        vec![
            KeyStep::Bytes {
                bytes: Bytes::Role { role: "key".into() },
            },
            KeyStep::Pbkdf2 {
                prf: HashId::Sha1,
                salt: Bytes::Hex { hex: "0011".into() },
                rounds: 10,
                len: 16,
            },
        ],
        vec![
            KeyStep::Bytes {
                bytes: Bytes::Role { role: "key".into() },
            },
            KeyStep::Xor {
                with: Bytes::Text { text: "k".into() },
            },
            KeyStep::Take { from: 0, to: 24 },
        ],
        vec![
            KeyStep::Bytes {
                bytes: Bytes::Role { role: "key".into() },
            },
            KeyStep::Prepend {
                bytes: Bytes::Name {
                    prefix: String::new(),
                    case: NameCase::Upper,
                    of: NameOf::Path,
                    encoding: studio_crypt::keytext::TextEncoding::Utf16Le,
                },
            },
            KeyStep::Hash {
                hash: HashId::Md5,
                before: None,
                after: None,
            },
        ],
        vec![
            KeyStep::Bytes {
                bytes: Bytes::Param {
                    name: "server".into(),
                },
            },
            KeyStep::Append {
                bytes: Bytes::Role { role: "key".into() },
            },
            KeyStep::Scrypt {
                salt: Bytes::Text { text: "s".into() },
                n: 16,
                r: 1,
                p: 1,
                len: 32,
            },
        ],
    ];
    for key in steps {
        let doc = RecipeDoc {
            params: vec![Param {
                name: "server".into(),
                about: String::new(),
                value: "shaiya".into(),
            }],
            ..with_layers(vec![cipher(
                recipe(Mode::Cfb, |r| {
                    r.header = 8;
                    r.iv = Iv::Zero;
                }),
                key,
            )])
        };
        round_trip(&doc, &plain, &key_role());
    }
}

/// A studio-ABI script decrypts with the host's AES by name, its key a role and its IV a param.
#[test]
fn a_script_calls_studio_crypt_by_name() {
    let source = "fn decode(level) { let b = archive_bytes(0, archive_len()); apply(b, \"aes-256-ctr\", 0, param(\"iv\"), 0); output(b); }\n\
                  fn encode(level) { let b = input_bytes(0, input_len()); apply(b, \"aes-256-ctr\", 0, param(\"iv\"), 0); output(b); }";
    let doc = RecipeDoc {
        params: vec![Param {
            name: "iv".into(),
            about: String::new(),
            value: "000102030405060708090a0b0c0d0e0f".into(),
        }],
        ..with_layers(vec![Layer::Script {
            source: source.into(),
            lang: ScriptLang::Rhai,
            roles: vec!["key".into()],
        }])
    };
    let plain = text();
    let (file, _) = round_trip(&doc, &plain, &key_role());
    // The same bytes as a CTR cipher layer reads, its IV put before them.
    let mut iv_first: Vec<u8> = (0..16).collect();
    iv_first.extend(&file);
    let as_ctr = with_layers(vec![cipher(ctr(), Vec::new())]);
    assert_eq!(
        &as_ctr.decrypt(&iv_first, &ctx(&key_role())).unwrap().plain[..],
        &plain[..]
    );
}

#[test]
fn a_script_without_encode_reads_but_is_read_only_and_says_which_layer() {
    let mut doc = RecipeDoc::single(recipe(Mode::Ofb, |_| {}));
    doc.layers.push(Layer::Group {
        layers: vec![Layer::Script {
            source: READ_ONLY.into(),
            lang: ScriptLang::Rhai,
            roles: Vec::new(),
        }],
    });
    doc.check().unwrap();
    assert!(!doc.writable());
    let why = doc.read_only_reason().unwrap();
    assert!(why.contains("layer 2.1") && why.contains("script"), "{why}");
    assert_eq!(
        doc.encrypt(b"x", &ctx(&key_role()), &doc.new_kept())
            .unwrap_err(),
        why
    );
}

#[test]
fn a_partial_layer_changing_the_length_of_fixed_ranges_opens_read_only() {
    let doc = with_layers(vec![Layer::Partial {
        ranges: Ranges::First { len: 64 },
        joined: false,
        layers: vec![Layer::Codec {
            size: None,
            codec: CodecSpec::Name(CodecName::Zlib),
        }],
    }]);
    doc.check().unwrap();
    assert!(doc.read_only_reason().unwrap().contains("read only"));
    let doc = with_layers(vec![Layer::Partial {
        ranges: Ranges::First { len: 64 },
        joined: false,
        layers: vec![cipher(recipe(Mode::Cbc, |r| r.padded = true), Vec::new())],
    }]);
    doc.check().unwrap();
    assert!(doc.read_only_reason().is_some());
}

#[test]
fn bad_recipe_files_are_refused_and_never_quoted() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bad-recipes");
    let mut n = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        let why = RecipeDoc::from_json(&bytes).expect_err(&path.display().to_string());
        assert!(why.len() < 400, "{}: {why}", path.display());
        n += 1;
    }
    assert!(n >= 28);
    let mut doc = layered();
    doc.layers[1] = Layer::Xor {
        with: Bytes::Role {
            role: "nobody".into(),
        },
    };
    assert!(doc.check().is_err());
    let mut doc = layered();
    doc.layers = vec![Layer::Reverse { bits: false }; MAX_LAYERS + 1];
    assert!(doc.check().is_err());
    let nested = (0..6).fold(Layer::Reverse { bits: false }, |l, _| Layer::Group {
        layers: vec![l],
    });
    assert!(
        with_layers(vec![nested])
            .check()
            .unwrap_err()
            .contains("nest")
    );
    let mut doc = layered();
    doc.layers[0] = cipher(
        recipe(Mode::Cbc, |_| {}),
        vec![KeyStep::Pbkdf2 {
            prf: HashId::Sha256,
            salt: Bytes::Text { text: "s".into() },
            rounds: u32::MAX,
            len: 32,
        }],
    );
    assert!(doc.check().is_err());
    assert!(RecipeDoc::from_json(&vec![b' '; MAX_FILE + 1]).is_err());
    // Unknown fields anywhere are refused.
    for json in [
        r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"reverse","extra":1}]}"#,
        r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"reverse"}],"extra":1}"#,
        r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"bogus":1}}]}"#,
        r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"shuffle","block":0,"order":{"kind":"reverse"}}]}"#,
        r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"partial","ranges":{"kind":"every","block":0,"len":0},"layers":[{"kind":"reverse"}]}]}"#,
    ] {
        assert!(RecipeDoc::from_json(json.as_bytes()).is_err(), "{json}");
    }
}

#[test]
fn a_zip_bomb_is_refused_before_it_grows() {
    let bomb = studio_crypt::codec::encode(
        &Codec::Zlib { level: Some(9) },
        &vec![0u8; MAX_OUTPUT + 4096],
    )
    .unwrap();
    let doc = with_layers(vec![Layer::Codec {
        size: None,
        codec: CodecSpec::Name(CodecName::Zlib),
    }]);
    assert!(doc.decrypt(&bomb, &ctx(&key_role())).is_err());
    let mut lie = 0xFFFF_FFF0u32.to_le_bytes().to_vec();
    lie.extend([0u8; 16]);
    let doc = with_layers(vec![Layer::Codec {
        size: None,
        codec: CodecSpec::Name(CodecName::Lz4Block),
    }]);
    assert!(doc.decrypt(&lie, &ctx(&key_role())).is_err());
}

#[test]
fn a_missing_key_file_says_so_without_naming_secrets() {
    let doc = layered();
    let why = doc.decrypt(&[0u8; 64], &ctx(&[])).unwrap_err();
    assert!(why.contains("no key file"), "{why}");
}

#[test]
fn old_role_forms_still_read() {
    for (old, form) in [
        ("text", RoleForm::Text),
        ("bytes", RoleForm::Raw),
        ("raw", RoleForm::Raw),
        ("hex", RoleForm::Hex),
        ("base64", RoleForm::Base64),
        ("pem", RoleForm::Pem),
        ("0x", RoleForm::ZeroXList),
    ] {
        let json = format!(r#"{{"name":"k","form":"{old}"}}"#);
        assert_eq!(serde_json::from_str::<Role>(&json).unwrap().form, form);
    }
    let json = r#"{"name":"k","form":{"kind":"password","encoding":"utf16Le"}}"#;
    assert!(serde_json::from_str::<Role>(json).is_ok());
    assert!(serde_json::from_str::<Role>(r#"{"name":"k","form":"rot13"}"#).is_err());
}

#[test]
fn cut_never_splits_a_character() {
    let mut s = "aé€😀".repeat(100);
    for max in 0..40 {
        let mut t = s.clone();
        cut(&mut t, max);
        assert!(t.len() <= max && s.starts_with(&t));
    }
    cut(&mut s, 1000);
    assert_eq!(s.len(), 1000.min(s.len()));
    let mut doc = layered();
    doc.layers[1] = Layer::Xor {
        with: Bytes::Role {
            role: "é".repeat(100),
        },
    };
    assert!(doc.check().is_err());
}

#[test]
fn a_recipe_cannot_put_key_bytes_in_the_data_or_an_iv() {
    let mut doc = layered();
    doc.layers[1] = Layer::Xor {
        with: Bytes::Role {
            role: "master".into(),
        },
    };
    assert!(doc.check().unwrap_err().contains("xor layer"));
    let iv_of = |iv: Vec<KeyStep>| RecipeDoc {
        layers: vec![Layer::Cipher {
            recipe: recipe(Mode::Cbc, |r| r.iv = Iv::FromKey),
            key: Vec::new(),
            iv,
            sbox: Vec::new(),
        }],
        ..RecipeDoc::single(recipe(Mode::Ecb, |_| {}))
    };
    let role = || Bytes::Role { role: "key".into() };
    let hash = || KeyStep::Hash {
        hash: HashId::Sha256,
        before: None,
        after: None,
    };
    assert!(
        iv_of(vec![
            KeyStep::Bytes { bytes: role() },
            KeyStep::Take { from: 0, to: 16 }
        ])
        .check()
        .is_err()
    );
    assert!(
        iv_of(vec![
            KeyStep::Bytes { bytes: role() },
            hash(),
            KeyStep::Take { from: 0, to: 16 }
        ])
        .check()
        .is_ok()
    );
    assert!(
        iv_of(vec![hash(), KeyStep::Append { bytes: role() }])
            .check()
            .is_err()
    );
}

#[test]
fn pbkdf2_rounds_are_bounded_in_all() {
    let step = || KeyStep::Pbkdf2 {
        prf: HashId::Sha256,
        salt: Bytes::Text { text: "s".into() },
        rounds: steps::MAX_ROUNDS,
        len: 32,
    };
    let mut doc = layered();
    doc.layers[0] = cipher(
        recipe(Mode::Cbc, |_| {}),
        vec![
            KeyStep::Bytes {
                bytes: Bytes::Role {
                    role: "master".into(),
                },
            },
            step(),
        ],
    );
    doc.check().unwrap();
    if let Layer::Cipher { key, .. } = &mut doc.layers[0] {
        key.push(step());
    }
    assert!(doc.check().unwrap_err().contains("rounds"));
}

/// `docs/sah-recipe.schema.json` is the schema of [`RecipeDoc`]: written anew when it is not, and the test fails.
#[test]
fn the_schema_file_is_current() {
    let schema = schemars::schema_for!(RecipeDoc);
    let text = serde_json::to_string_pretty(&schema).unwrap() + "\n";
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/sah-recipe.schema.json");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    if old != text {
        std::fs::write(&path, &text).unwrap();
        panic!(
            "docs/sah-recipe.schema.json was stale and has been written again: run the test again"
        );
    }
}
