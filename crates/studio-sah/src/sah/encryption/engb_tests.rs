//! The language constructs added for the red team's gap list: each test opens bytes sealed by hand (or by the
//! construct's own definition) and writes them back.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::doc::{Context, EntryInfo, Kept, RecipeDoc};

type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

fn doc(head: &str, layers: &str) -> RecipeDoc {
    RecipeDoc::from_json(
        format!(r#"{{"format":"sah-recipe","version":1,{head}"layers":[{layers}]}}"#).as_bytes(),
    )
    .unwrap_or_else(|e| panic!("{e}: {layers}"))
}

fn roles(pairs: &[(&str, &[u8])]) -> Roles {
    pairs
        .iter()
        .map(|(n, b)| ((*n).to_string(), Zeroizing::new(b.to_vec())))
        .collect()
}

fn ctx(roles: &Roles) -> Context<'_> {
    Context {
        scripts: true,
        ..Context::new(roles, "data.sah")
    }
    .with_key_writes(true)
}

fn fresh(d: &RecipeDoc) -> Vec<Kept> {
    d.layers.iter().map(super::layers::fresh).collect()
}

/// Opened, then written back new and opened again to the same bytes.
fn round(d: &RecipeDoc, c: &Context, file: &[u8]) -> Vec<u8> {
    let plain = d.decrypt(file, c).unwrap().plain.to_vec();
    let again = d.encrypt(&plain, c, &fresh(d)).unwrap();
    assert_eq!(d.decrypt(&again, c).unwrap().plain.to_vec(), plain);
    plain
}

const ENTRY: EntryInfo<'static> = EntryInfo {
    name: b"Item.dds",
    path: b"data\\Item\\Item.dds",
    offset: 0x1234,
    size: 40,
    index: 3,
    time: Some(0x0102_0304),
    root: 5,
};

fn entry_ctx(roles: &Roles) -> Context<'_> {
    ctx(roles).with_entry(ENTRY)
}

/// The bytes a `bytes` key step makes from `source`, in an entry recipe: read back by xoring them into zeros.
fn source_bytes(source: &str) -> Vec<u8> {
    let d = doc(
        r#""target":"entry","#,
        &format!(
            r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{{"step":"bytes","bytes":{source}}}]}}"#
        ),
    );
    let r = Roles::new();
    let c = entry_ctx(&r);
    let n = 64;
    let plain = d.decrypt(&vec![0u8; n], &c).unwrap().plain.to_vec();
    // The xor key repeats: its first period is the source's bytes.
    let len = (1..=n)
        .find(|&p| plain.iter().enumerate().all(|(i, b)| *b == plain[i % p]))
        .unwrap();
    plain[..len].to_vec()
}

#[test]
fn entry_paths_take_a_separator_a_lead_a_root_a_case_and_an_encoding() {
    assert_eq!(
        source_bytes(r#"{"from":"entryPath"}"#),
        b"data\\Item\\Item.dds"
    );
    assert_eq!(
        source_bytes(r#"{"from":"entryPath","sep":"/"}"#),
        b"data/Item/Item.dds"
    );
    assert_eq!(
        source_bytes(r#"{"from":"entryPath","sep":"/","lead":true,"root":"drop"}"#),
        b"/Item/Item.dds"
    );
    assert_eq!(
        source_bytes(r#"{"from":"entryPath","case":"lower","root":"drop"}"#),
        b"item\\item.dds"
    );
    assert_eq!(
        source_bytes(r#"{"from":"entryName","case":"upper"}"#),
        b"ITEM.DDS"
    );
    let utf16 = source_bytes(r#"{"from":"entryName","encoding":"utf16Le"}"#);
    assert_eq!(
        utf16,
        "Item.dds"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    );
    let be = source_bytes(r#"{"from":"entryName","encoding":"utf16Be"}"#);
    assert_eq!(be[..2], [0, b'I']);
}

#[test]
fn a_cp949_name_is_re_encoded_to_utf8() {
    // "무기" in CP949, in a folder.
    let name = [0xb9, 0xab, 0xb1, 0xe2];
    let path = [b"data\\".as_slice(), &name].concat();
    let d = doc(
        r#""target":"entry","#,
        r#"{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"entryPath","encoding":"utf8","root":"drop"}}]}"#,
    );
    let r = Roles::new();
    let c = ctx(&r).with_entry(EntryInfo {
        name: &name,
        path: &path,
        ..ENTRY
    });
    let plain = d.decrypt(&[0u8; 6], &c).unwrap().plain.to_vec();
    assert_eq!(plain, "무기".as_bytes());
}

#[test]
fn entry_numbers_take_hex_div_and_add_and_the_time_reads() {
    assert_eq!(
        source_bytes(r#"{"from":"entryOffset","form":"hex8"}"#),
        b"00001234"
    );
    assert_eq!(
        source_bytes(r#"{"from":"entryOffset","form":"hex8Upper","div":16}"#),
        b"00000123"
    );
    assert_eq!(
        source_bytes(r#"{"from":"entryIndex","form":"u32be","add":-1}"#),
        [0, 0, 0, 2]
    );
    assert_eq!(
        source_bytes(r#"{"from":"entryTime","form":"u32le"}"#),
        [4, 3, 2, 1]
    );
    // No division by zero, no number below zero.
    let bad = RecipeDoc::from_json(
        br#"{"format":"sah-recipe","version":1,"target":"entry","layers":[{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"entryIndex","div":0}}]}]}"#,
    );
    assert!(bad.is_err());
}

#[test]
fn a_frame_is_read_checked_and_written_anew() {
    let d = doc(
        "",
        r#"{"kind":"frame","head":[{"field":"magic","hex":"46524d31"},{"field":"length","width":4},{"field":"digest","hash":"crc32","reverse":true}],"align":16}"#,
    );
    let body = b"hello frame";
    let mut crc = studio_crypt::hash::digest(studio_crypt::hash::HashId::Crc32, &[body]);
    crc.reverse();
    let mut file = b"FRM1".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(crc);
    file.extend(body);
    file.resize(32, 0);
    let r = Roles::new();
    let c = ctx(&r);
    assert_eq!(round(&d, &c, &file), body);
    assert_eq!(d.encrypt(body, &c, &fresh(&d)).unwrap(), file);
    // A wrong CRC, magic or trailing byte is refused.
    for at in [0, 8, 31] {
        let mut bad = file.clone();
        bad[at] ^= 1;
        assert!(d.decrypt(&bad, &c).is_err(), "{at}");
    }
    // Aligned with no length before the bytes: refused by the check.
    assert!(RecipeDoc::from_json(
        br#"{"format":"sah-recipe","version":1,"layers":[{"kind":"frame","tail":[{"field":"length","width":4}],"align":8}]}"#
    )
    .is_err());
}

#[test]
fn a_codec_may_follow_its_plain_size() {
    let d = doc(
        "",
        r#"{"kind":"codec","codec":{"codec":"zlib"},"size":{"width":4,"bigEndian":true}}"#,
    );
    let r = Roles::new();
    let c = ctx(&r);
    let plain = b"some bytes some bytes some bytes".to_vec();
    let sealed = d.encrypt(&plain, &c, &fresh(&d)).unwrap();
    assert_eq!(sealed[..4], (plain.len() as u32).to_be_bytes());
    assert_eq!(round(&d, &c, &sealed), plain);
    let mut lie = sealed.clone();
    lie[3] ^= 1;
    assert!(d.decrypt(&lie, &c).is_err());
}

#[test]
fn small_bytes_are_left_plain_by_min_size() {
    let d = doc(
        "",
        r#"{"kind":"minSize","min":8,"layers":[{"kind":"xor","with":{"from":"hex","hex":"ff"}}]}"#,
    );
    let r = Roles::new();
    let c = ctx(&r);
    assert_eq!(d.decrypt(b"short", &c).unwrap().plain.to_vec(), b"short");
    assert_eq!(d.encrypt(b"short", &c, &fresh(&d)).unwrap(), b"short");
    let long = [0u8; 9];
    assert_eq!(d.decrypt(&long, &c).unwrap().plain.to_vec(), [0xff; 9]);
    assert_eq!(round(&d, &c, &long), [0xff; 9]);
}

/// ECB and CBC with a last block shorter than a whole one: kept plain, or xored with the encryption of the last
/// whole ciphertext block (residual block termination), checked against AES by hand.
#[test]
fn a_short_last_block_is_kept_plain_or_xored() {
    use studio_crypt::block::{BlockSpec, CipherId, new_block};
    let key = [9u8; 16];
    let aes = new_block(&BlockSpec::new(CipherId::Aes), &key).unwrap();
    let enc = |b: &[u8]| {
        let mut block = b.to_vec();
        aes.encrypt_block(&mut block);
        block
    };
    let plain: Vec<u8> = (0u8..21).collect();
    let r = roles(&[("key", &key)]);
    let c = ctx(&r);
    // ECB, the 5 last bytes plain.
    let ecb = doc(
        "",
        r#"{"kind":"cipher","recipe":{"mode":"ecb","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"tail":"plain"}}"#,
    );
    let mut want = enc(&plain[..16]);
    want.extend(&plain[16..]);
    assert_eq!(ecb.encrypt(&plain, &c, &fresh(&ecb)).unwrap(), want);
    assert_eq!(round(&ecb, &c, &want), plain);
    // CBC with a zero IV, the tail xored with E(C0).
    let cbc = doc(
        "",
        r#"{"kind":"cipher","recipe":{"mode":"cbc","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"tail":"xor"}}"#,
    );
    let c0 = enc(&plain[..16]);
    let mask = enc(&c0);
    let mut want = c0.clone();
    want.extend(plain[16..].iter().zip(&mask).map(|(a, b)| a ^ b));
    assert_eq!(cbc.encrypt(&plain, &c, &fresh(&cbc)).unwrap(), want);
    assert_eq!(round(&cbc, &c, &want), plain);
    // Shorter than a block: xored with E(IV).
    let mut want = Vec::new();
    want.extend(plain[..5].iter().zip(enc(&[0; 16])).map(|(a, b)| a ^ b));
    assert_eq!(cbc.encrypt(&plain[..5], &c, &fresh(&cbc)).unwrap(), want);
    // Not with a padding.
    assert!(RecipeDoc::from_json(
        br#"{"format":"sah-recipe","version":1,"layers":[{"kind":"cipher","recipe":{"mode":"cbc","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"padded":true,"tail":"plain"}}]}"#
    )
    .is_err());
}

/// An entry of no bytes opens to none in a mode that keeps the length.
#[test]
fn an_empty_entry_opens_in_a_length_keeping_mode() {
    let r = roles(&[("key", &[1u8; 16])]);
    let c = entry_ctx(&r);
    for mode in ["ctr", "ofb", "cfb"] {
        let d = doc(
            r#""target":"entry","#,
            &format!(
                r#"{{"kind":"cipher","recipe":{{"mode":"{mode}","kdf":{{"kind":"raw"}},"header":0,"iv":{{"kind":"fromKey"}}}},"iv":[{{"step":"bytes","bytes":{{"from":"entryIndex"}}}},{{"step":"hash","hash":"md5"}}]}}"#
            ),
        );
        assert!(d.decrypt(&[], &c).unwrap().plain.is_empty(), "{mode}");
        assert!(d.encrypt(&[], &c, &fresh(&d)).unwrap().is_empty(), "{mode}");
    }
}

/// Labels: a raw 8-byte DES key is DES-CBC, with no key size.
#[test]
fn a_raw_des_key_is_labelled_des_cbc() {
    let d = doc(
        "",
        r#"{"kind":"cipher","recipe":{"mode":"cbc","cipher":{"cipher":"des"},"kdf":{"kind":"raw"},"header":8,"iv":{"kind":"at","pos":{"at":0}},"padded":true}}"#,
    );
    let words = d.layers[0].words();
    assert!(words.starts_with("DES-CBC"), "{words}");
    let camellia = doc(
        "",
        r#"{"kind":"cipher","recipe":{"mode":"cbc","cipher":{"cipher":"camellia"},"kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"padded":true}}"#,
    );
    // Camellia takes three key sizes: with a raw key, none is named.
    assert!(camellia.layers[0].words().starts_with("Camellia-CBC"));
}

/// A GCM cipher inside a partial layer authenticates the plain header before its range (`aad.outer`).
#[test]
fn a_cipher_in_a_partial_layer_authenticates_the_header_before_it() {
    let d = doc(
        "",
        r#"{"kind":"partial","ranges":{"kind":"from","pos":{"at":8}},"layers":[{"kind":"cipher","recipe":{"mode":"gcm","kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"tag":{"at":16,"fromEnd":true},"trailer":16,"aad":{"outer":[{"from":{"at":0},"to":{"at":8}}]}}}]}"#,
    );
    let r = roles(&[("key", &[3u8; 16])]);
    let c = ctx(&r);
    let plain = b"HEADER!!the index bytes".to_vec();
    let sealed = d.encrypt(&plain, &c, &fresh(&d)).unwrap();
    assert_eq!(sealed[..8], plain[..8]);
    assert_eq!(round(&d, &c, &sealed), plain);
    // The plain header is authenticated.
    let mut bad = sealed.clone();
    bad[2] ^= 1;
    assert!(d.decrypt(&bad, &c).is_err());
    // Over bytes its partial layer changes: refused.
    let over = doc(
        "",
        r#"{"kind":"partial","ranges":{"kind":"from","pos":{"at":8}},"layers":[{"kind":"cipher","recipe":{"mode":"gcm","kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"tag":{"at":16,"fromEnd":true},"trailer":16,"aad":{"outer":[{"from":{"at":0},"to":{"at":9}}]}}}]}"#,
    );
    assert!(over.encrypt(&plain, &c, &fresh(&over)).is_err());
}

/// IV steps make as many bytes as the nonce takes (GCM-SIV's 12, Salsa20's 8), not a block.
#[test]
fn iv_steps_make_the_nonce_length() {
    let r = roles(&[("key", &[5u8; 32])]);
    let c = ctx(&r);
    for (recipe, take) in [
        (
            r#"{"mode":"gcmSiv","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"fromKey"},"tag":{"at":16,"fromEnd":true},"trailer":16}"#,
            12,
        ),
        (
            r#"{"mode":"stream","stream":{"kind":"salsa","rounds":"r20"},"kdf":{"kind":"raw"},"header":0,"iv":{"kind":"fromKey"}}"#,
            8,
        ),
    ] {
        let d = doc(
            "",
            &format!(
                r#"{{"kind":"cipher","recipe":{recipe},"iv":[{{"step":"bytes","bytes":{{"from":"role","role":"key"}}}},{{"step":"hash","hash":"sha256"}},{{"step":"take","from":0,"to":{take}}}]}}"#
            ),
        );
        let sealed = d.encrypt(b"some plain bytes", &c, &fresh(&d)).unwrap();
        assert_eq!(round(&d, &c, &sealed), b"some plain bytes");
    }
}

fn aes_enc(key: &[u8], block: &[u8]) -> Vec<u8> {
    use studio_crypt::block::{BlockSpec, CipherId, new_block};
    let b = new_block(&BlockSpec::new(CipherId::Aes), key).unwrap();
    let mut out = block.to_vec();
    b.encrypt_block(&mut out);
    out
}

fn cipher_doc(head: &str, recipe: &str, steps: &str) -> RecipeDoc {
    doc(
        head,
        &format!(r#"{{"kind":"cipher","recipe":{recipe}{steps}}}"#),
    )
}

/// CTR's counter field starts from a stated value: written over the IV's (the rest of a 12-byte nonce) or added.
#[test]
fn a_ctr_counter_starts_where_said() {
    let key = [4u8; 16];
    let r = roles(&[("key", &key)]);
    let c = ctx(&r);
    let nonce = [0xabu8; 12];
    let plain: Vec<u8> = (0..40u8).collect();
    let block = |n: u32| [&nonce[..], &n.to_be_bytes()].concat();
    let ks: Vec<u8> = (1..=3).flat_map(|n| aes_enc(&key, &block(n))).collect();
    let want: Vec<u8> = [
        &nonce[..],
        &plain
            .iter()
            .zip(&ks)
            .map(|(p, k)| p ^ k)
            .collect::<Vec<_>>(),
    ]
    .concat();
    let d = cipher_doc(
        "",
        r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"nonceLen":12,"counterStart":{"value":1}}"#,
        "",
    );
    assert_eq!(d.decrypt(&want, &c).unwrap().plain.to_vec(), plain);
    // Added to a counter field the IV holds: 16-byte IV ending in 0, plus 1.
    let added = cipher_doc(
        "",
        r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"counter":{"offset":12,"width":4,"bigEndian":true},"counterStart":{"value":1,"add":true}}"#,
        "",
    );
    let file = [&block(0)[..], &want[12..]].concat();
    assert_eq!(added.decrypt(&file, &c).unwrap().plain.to_vec(), plain);
    assert_eq!(round(&added, &c, &file), plain);
    // Not for another mode, not wider than its field.
    for bad in [
        r#"{"mode":"cbc","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"padded":true,"counterStart":{"value":1}}"#,
        r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"counter":{"offset":15,"width":1,"bigEndian":true},"counterStart":{"value":256}}"#,
    ] {
        let json = format!(
            r#"{{"format":"sah-recipe","version":1,"layers":[{{"kind":"cipher","recipe":{bad}}}]}}"#
        );
        assert!(RecipeDoc::from_json(json.as_bytes()).is_err(), "{bad}");
    }
}

/// Chunk nonces u32be(chunk) followed by zeros: a zero IV, the chunk's number added at byte 0.
#[test]
fn chunk_nonces_may_be_the_number_then_zeros() {
    let key = [6u8; 16];
    let r = roles(&[("key", &key)]);
    let c = ctx(&r);
    let d = cipher_doc(
        "",
        r#"{"mode":"gcm","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"chunk":{"size":16,"nonce":"xorBe","rule":{"op":"add","bigEndian":true,"at":0,"width":4}}}"#,
        "",
    );
    let plain: Vec<u8> = (0..20u8).collect();
    let sealed = d.encrypt(&plain, &c, &fresh(&d)).unwrap();
    assert_eq!(sealed.len(), 20 + 2 * 16);
    // Its second chunk (4 bytes and a tag) opens as one GCM message under nonce 00000001 ‖ zeros.
    let one = cipher_doc(
        "",
        r#"{"mode":"gcm","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"fromKey"},"tag":{"at":16,"fromEnd":true},"trailer":16}"#,
        r#","iv":[{"step":"bytes","bytes":{"from":"hex","hex":"000000010000000000000000"}}]"#,
    );
    assert_eq!(
        one.decrypt(&sealed[32..], &c).unwrap().plain.to_vec(),
        plain[16..]
    );
    assert_eq!(round(&d, &c, &sealed), plain);
}

/// Blocks dealt into piles, and sorted by a keyed HMAC of their numbers.
#[test]
fn shuffles_deal_and_sort_by_a_keyed_hmac() {
    let plain: Vec<u8> = (0..7u8).flat_map(|i| [i; 2]).collect();
    let r = roles(&[("key", b"shuffle key")]);
    let c = ctx(&r);
    let deal = doc(
        "",
        r#"{"kind":"shuffle","block":2,"order":{"kind":"deal","ways":3}}"#,
    );
    let stored = deal.encrypt(&plain, &c, &fresh(&deal)).unwrap();
    let order: Vec<u8> = stored.chunks(2).map(|b| b[0]).collect();
    assert_eq!(order, [0, 3, 6, 1, 4, 2, 5]);
    assert_eq!(round(&deal, &c, &stored), plain);
    let keyed = doc(
        r#""roles":[{"name":"key"}],"#,
        r#"{"kind":"shuffle","block":2,"order":{"kind":"keyed","hash":"sha256"}}"#,
    );
    let stored = keyed.encrypt(&plain, &c, &fresh(&keyed)).unwrap();
    let mut want: Vec<(Vec<u8>, u8)> = (0..7u32)
        .map(|i| {
            let tag = studio_crypt::hash::hmac(
                studio_crypt::hash::HashId::Sha256,
                b"shuffle key",
                &[&i.to_le_bytes()],
            );
            (tag.unwrap(), i as u8)
        })
        .collect();
    want.sort();
    let order: Vec<u8> = stored.chunks(2).map(|b| b[0]).collect();
    assert_eq!(order, want.iter().map(|(_, i)| *i).collect::<Vec<_>>());
    assert_eq!(round(&keyed, &c, &stored), plain);
    // Only a keyed order takes a key.
    assert!(RecipeDoc::from_json(
        br#"{"format":"sah-recipe","version":1,"layers":[{"kind":"shuffle","block":2,"order":{"kind":"reverse"},"key":[{"step":"bytes","bytes":{"from":"hex","hex":"01"}}]}]}"#
    )
    .is_err());
}

/// A generator's bytes added or taken away, its seed from the key's first 4 bytes.
#[test]
fn a_generator_combines_by_add_or_sub_and_seeds_from_the_key() {
    let r = roles(&[("key", &0x1234_5678u32.to_le_bytes())]);
    let c = ctx(&r);
    let plain: Vec<u8> = (0..32u8).collect();
    let mut ks = vec![0u8; 32];
    studio_crypt::bytewise::encrypt(
        &studio_crypt::bytewise::ByteScheme::Lcg {
            mul: 214_013,
            inc: 2_531_011,
            seed: 0x1234_5678,
            shift: 2,
        },
        &mut ks,
    )
    .unwrap();
    for (combine, f) in [
        ("add", u8::wrapping_add as fn(u8, u8) -> u8),
        ("sub", u8::wrapping_sub),
        ("xor", |a: u8, b: u8| a ^ b),
    ] {
        let d = doc(
            r#""roles":[{"name":"key"}],"#,
            &format!(
                r#"{{"kind":"bytewise","scheme":{{"kind":"prng","generator":{{"kind":"lcg","mul":214013,"inc":2531011,"shift":2}},"combine":"{combine}"}}}}"#
            ),
        );
        let want: Vec<u8> = plain.iter().zip(&ks).map(|(&p, &k)| f(p, k)).collect();
        assert_eq!(
            d.encrypt(&plain, &c, &fresh(&d)).unwrap(),
            want,
            "{combine}"
        );
        assert_eq!(round(&d, &c, &want), plain);
    }
}

/// An HKDF's info joined from parts, the entry's time among them.
#[test]
fn hkdf_info_joins_parts_with_the_entry_time() {
    let r = roles(&[("key", &[8u8; 16])]);
    let c = entry_ctx(&r);
    let with_info = |info: &str| {
        doc(
            r#""target":"entry","#,
            &format!(
                r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{{"step":"bytes","bytes":{{"from":"role","role":"key"}}}},{{"step":"hkdf","len":16,"info":{info}}}]}}"#
            ),
        )
    };
    let parts = with_info(
        r#"{"from":"concat","parts":[{"from":"text","text":"v1:"},{"from":"entryTime","form":"u32be"}]}"#,
    );
    let literal = with_info(r#"{"from":"hex","hex":"76313a01020304"}"#);
    let zeros = [0u8; 16];
    assert_eq!(
        parts.decrypt(&zeros, &c).unwrap().plain.to_vec(),
        literal.decrypt(&zeros, &c).unwrap().plain.to_vec()
    );
}

/// TEA and XTEA with big-endian words (both swaps) and another delta; XXTEA as a bytewise layer.
#[test]
fn tea_family_byte_orders_deltas_and_xxtea() {
    use studio_crypt::block::{BlockSpec, CipherId, new_block};
    let key: Vec<u8> = (0..16u8).collect();
    let r = roles(&[("key", &key)]);
    let c = ctx(&r);
    let ecb = |cipher: &str| {
        cipher_doc(
            "",
            &format!(
                r#"{{"mode":"ecb","cipher":{cipher},"kdf":{{"kind":"raw"}},"header":0,"iv":{{"kind":"zero"}}}}"#
            ),
            "",
        )
    };
    let plain = [0x41u8; 16];
    let std = ecb(r#"{"cipher":"xtea"}"#).encrypt(
        &plain,
        &c,
        &[Kept::Cipher {
            head: vec![],
            tail: vec![],
        }],
    );
    let stated = ecb(r#"{"cipher":"xtea","variant":{"delta":2654435769}}"#).encrypt(
        &plain,
        &c,
        &[Kept::Cipher {
            head: vec![],
            tail: vec![],
        }],
    );
    assert_eq!(std.unwrap(), stated.unwrap());
    let other = ecb(r#"{"cipher":"xtea","variant":{"delta":1640531527}}"#);
    let sealed = other.encrypt(&plain, &c, &fresh(&other)).unwrap();
    assert_ne!(
        sealed,
        ecb(r#"{"cipher":"xtea"}"#)
            .encrypt(&plain, &c, &fresh(&other))
            .unwrap()
    );
    assert_eq!(round(&other, &c, &sealed), plain);
    // Big-endian TEA: both word swaps, as the Klockstone tables load them.
    let be = BlockSpec {
        variant: studio_crypt::block::Variant {
            swap_key_words: true,
            swap_block_words: true,
            ..Default::default()
        },
        ..BlockSpec::new(CipherId::Tea)
    };
    let mut want = plain[..8].to_vec();
    new_block(&be, &key).unwrap().encrypt_block(&mut want);
    let got = ecb(r#"{"cipher":"tea","variant":{"swapKeyWords":true,"swapBlockWords":true}}"#)
        .encrypt(&plain[..8], &c, &fresh(&other))
        .unwrap();
    assert_eq!(got, want);
    // A delta is for TEA and XTEA only.
    assert!(RecipeDoc::from_json(
        br#"{"format":"sah-recipe","version":1,"layers":[{"kind":"cipher","recipe":{"mode":"ecb","cipher":{"cipher":"aes","variant":{"delta":1}},"kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}}]}"#
    )
    .is_err());
    // XXTEA over the whole bytes, words little- or big-endian.
    let xx = doc(
        r#""roles":[{"name":"key"}],"#,
        r#"{"kind":"bytewise","scheme":{"kind":"xxtea"}}"#,
    );
    let data: Vec<u8> = (0..24u8).collect();
    let mut want = data.clone();
    studio_crypt::block::xxtea_encrypt(&mut want, &key.clone().try_into().unwrap()).unwrap();
    assert_eq!(xx.encrypt(&data, &c, &fresh(&xx)).unwrap(), want);
    let xxbe = doc(
        r#""roles":[{"name":"key"}],"#,
        r#"{"kind":"bytewise","scheme":{"kind":"xxtea","bigEndian":true}}"#,
    );
    let sealed = xxbe.encrypt(&data, &c, &fresh(&xxbe)).unwrap();
    assert_ne!(sealed, want);
    assert_eq!(round(&xxbe, &c, &sealed), data);
    assert!(xx.decrypt(&data[..6], &c).is_err());
}

/// FNV-1a (the reference suite's vectors), a repeated hash, an encrypted template, interleaved units, a JSON byte
/// array, a part and a row of a key file, an unwrap keyed by steps.
#[test]
fn key_steps_added_for_the_red_team() {
    let table: Vec<u8> = (0..64u8).collect();
    let json = br#"{"k":[1,2,3,255]}"#;
    let r = roles(&[
        ("key", &[7u8; 16]),
        ("a", b"AAAABBBB"),
        ("b", b"aaaabbbb"),
        ("t", &table),
        ("j", json),
    ]);
    let c = entry_ctx(&r);
    let key_of = |steps: &str| {
        let d = doc(
            r#""target":"entry","roles":[{"name":"key"},{"name":"a"},{"name":"b"},{"name":"t"},{"name":"j"}],"#,
            &format!(r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{steps}]}}"#),
        );
        let n = 64;
        let out = d.decrypt(&vec![0u8; n], &c).unwrap().plain.to_vec();
        let len = (1..=n)
            .find(|&p| out.iter().enumerate().all(|(i, b)| *b == out[i % p]))
            .unwrap();
        out[..len].to_vec()
    };
    let text = |t: &str| format!(r#"{{"step":"bytes","bytes":{{"from":"text","text":"{t}"}}}}"#);
    assert_eq!(
        key_of(&format!(
            r#"{},{{"step":"fnv1a","bits":32,"form":"u32be"}}"#,
            text("a")
        )),
        0xe40c_292cu32.to_be_bytes()
    );
    assert_eq!(
        key_of(&format!(
            r#"{},{{"step":"fnv1a","bits":32,"form":"hex8"}}"#,
            text("foobar")
        )),
        b"bf9cf968"
    );
    assert_eq!(
        key_of(&format!(
            r#"{},{{"step":"fnv1a","bits":64,"form":"u64be"}}"#,
            text("foobar")
        )),
        0x8594_4171_f739_67e8u64.to_be_bytes()
    );
    // SHA-256 three times over.
    let mut h = b"pw".to_vec();
    for _ in 0..3 {
        h = studio_crypt::hash::digest(studio_crypt::hash::HashId::Sha256, &[&h]);
    }
    assert_eq!(
        key_of(&format!(
            r#"{},{{"step":"repeat","times":3,"steps":[{{"step":"hash","hash":"sha256"}}]}}"#,
            text("pw")
        )),
        h
    );
    // A key made by encrypting a template with AES-ECB.
    let tpl = [0x11u8; 16];
    assert_eq!(
        key_of(
            r#"{"step":"bytes","bytes":{"from":"hex","hex":"11111111111111111111111111111111"}},{"step":"encrypt","key":[{"step":"bytes","bytes":{"from":"role","role":"key"}}]}"#
        ),
        aes_enc(&[7u8; 16], &tpl)
    );
    assert_eq!(
        key_of(r#"{"step":"interleave","roles":["a","b"],"unit":4}"#),
        b"AAAAaaaaBBBBbbbb"
    );
    assert_eq!(
        key_of(
            r#"{"step":"bytes","bytes":{"from":"role","role":"j"}},{"step":"field","pointer":"/k"}"#
        ),
        [1, 2, 3, 255]
    );
    assert_eq!(
        key_of(r#"{"step":"bytes","bytes":{"from":"rolePart","role":"t","at":40,"len":8}}"#),
        table[40..48]
    );
    // Entry 3's row of 8-byte rows.
    assert_eq!(
        key_of(r#"{"step":"bytes","bytes":{"from":"roleRow","role":"t","len":8}}"#),
        table[24..32]
    );
    assert_eq!(
        key_of(r#"{"step":"bytes","bytes":{"from":"roleRow","role":"t","len":8,"rows":2}}"#),
        table[8..16]
    );
    // An AES key wrap whose key-encryption key is made by steps (a field of the JSON key file, hashed).
    let kek =
        studio_crypt::hash::digest(studio_crypt::hash::HashId::Sha256, &[&[1u8, 2, 3, 255][..]]);
    let wrapped = studio_crypt::wrap::aes_kw_wrap(&kek, &(1..=16u8).collect::<Vec<_>>()).unwrap();
    assert_eq!(
        key_of(&format!(
            r#"{{"step":"bytes","bytes":{{"from":"hex","hex":"{}"}}}},{{"step":"unwrap","algo":"aesKw","key":[{{"step":"bytes","bytes":{{"from":"role","role":"j"}}}},{{"step":"field","pointer":"/k"}},{{"step":"hash","hash":"sha256"}}]}}"#,
            hex::encode(&wrapped)
        )),
        (1..=16u8).collect::<Vec<_>>()
    );
}

/// Ascii85 and base32 armour, the byte transforms, a cut Poly1305 tag, constant additional data, XTS's first unit
/// from the entry's offset and GCM with a long nonce.
#[test]
fn layers_added_for_the_red_team() {
    let r = roles(&[
        ("key", &[3u8; 32]),
        ("sbox", &(0..=255u8).rev().collect::<Vec<_>>()),
    ]);
    let c = entry_ctx(&r);
    let plain: Vec<u8> = (0..48u8).collect();
    for text in [
        r#"{"kind":"ascii85"}"#,
        r#"{"kind":"base32"}"#,
        r#"{"kind":"base32NoPad","line":16}"#,
    ] {
        let d = doc("", &format!(r#"{{"kind":"armor","text":{text}}}"#));
        let sealed = d.encrypt(&plain, &c, &fresh(&d)).unwrap();
        assert!(sealed.iter().all(u8::is_ascii));
        assert_eq!(round(&d, &c, &sealed), plain);
    }
    let bytewise = |scheme: &str, key: &str| {
        doc(
            r#""roles":[{"name":"key"},{"name":"sbox"}],"#,
            &format!(r#"{{"kind":"bytewise","scheme":{scheme}{key}}}"#),
        )
    };
    let sbox = bytewise(
        r#"{"kind":"sbox"}"#,
        r#","key":[{"step":"bytes","bytes":{"from":"role","role":"sbox"}}]"#,
    );
    assert_eq!(
        sbox.encrypt(&[0, 1, 255], &c, &fresh(&sbox)).unwrap(),
        [255, 254, 0]
    );
    let swap = bytewise(r#"{"kind":"swapBytes","width":4}"#, "");
    assert_eq!(
        swap.encrypt(&[1, 2, 3, 4, 5], &c, &fresh(&swap)).unwrap(),
        [4, 3, 2, 1, 5]
    );
    let addrot = bytewise(
        r#"{"kind":"addRotate","bits":3}"#,
        r#","key":[{"step":"bytes","bytes":{"from":"hex","hex":"01"}}]"#,
    );
    assert_eq!(
        addrot.encrypt(&[0x10], &c, &fresh(&addrot)).unwrap(),
        [0x11u8.rotate_left(3)]
    );
    let delta = bytewise(r#"{"kind":"delta"}"#, "");
    assert_eq!(
        delta.encrypt(&[5, 7, 6], &c, &fresh(&delta)).unwrap(),
        [5, 2, 255]
    );
    for d in [&sbox, &swap, &addrot, &delta] {
        let sealed = d.encrypt(&plain, &c, &fresh(d)).unwrap();
        assert_eq!(round(d, &c, &sealed), plain);
    }
    // ChaCha20-Poly1305 with its tag cut to 10 bytes.
    let cut = cipher_doc(
        "",
        r#"{"mode":"stream","stream":{"kind":"chaCha20Poly1305"},"kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"tag":{"at":10,"fromEnd":true},"trailer":10,"tagLen":10}"#,
        "",
    );
    let sealed = cut.encrypt(&plain, &c, &fresh(&cut)).unwrap();
    assert_eq!(sealed.len(), 12 + 48 + 10);
    assert_eq!(round(&cut, &c, &sealed), plain);
    let mut bad = sealed.clone();
    bad[20] ^= 1;
    assert!(cut.decrypt(&bad, &c).is_err());
    // SIV with constant additional data: other constant, no open.
    let siv = |hex: &str| {
        cipher_doc(
            "",
            &format!(
                r#"{{"mode":"siv","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"zero"}},"tag":{{"at":0}},"aad":{{"hex":"{hex}"}}}}"#
            ),
            "",
        )
    };
    let sealed = siv("53414831")
        .encrypt(&plain, &c, &fresh(&siv("53414831")))
        .unwrap();
    assert_eq!(round(&siv("53414831"), &c, &sealed), plain);
    assert!(siv("53414832").decrypt(&sealed, &c).is_err());
    // XTS, the first unit the entry's offset over 512 (0x1234 / 512 = 9).
    let r32 = roles(&[("key", &[5u8; 32])]);
    let c32 = entry_ctx(&r32);
    let xts = |unit: &str| {
        cipher_doc(
            r#""target":"entry","#,
            &format!(
                r#"{{"mode":"xts","kdf":{{"kind":"raw"}},"header":0,"iv":{{"kind":"zero"}},"xts":{{"sector":16{unit}}}}}"#
            ),
            "",
        )
    };
    let from_offset = cipher_doc(
        r#""target":"entry","#,
        r#"{"mode":"xts","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"xts":{"sector":16},"unitFromOffset":512}"#,
        "",
    );
    let sealed = from_offset
        .encrypt(&plain, &c32, &fresh(&from_offset))
        .unwrap();
    assert_eq!(
        xts(r#","first":9"#)
            .decrypt(&sealed, &c32)
            .unwrap()
            .plain
            .to_vec(),
        plain
    );
    assert_ne!(
        xts("").decrypt(&sealed, &c32).unwrap().plain.to_vec(),
        plain
    );
    // GCM with a 64-byte nonce (GHASH makes its first counter block).
    let gcm = cipher_doc(
        "",
        r#"{"mode":"gcm","kdf":{"kind":"raw"},"header":64,"iv":{"kind":"at","pos":{"at":0}},"nonceLen":64,"tag":{"at":16,"fromEnd":true},"trailer":16}"#,
        "",
    );
    let sealed = gcm.encrypt(&plain, &c, &fresh(&gcm)).unwrap();
    assert_eq!(round(&gcm, &c, &sealed), plain);
}
