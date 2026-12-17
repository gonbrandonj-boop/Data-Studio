//! Key steps run: the bytes each makes from the last, under its bounds.

use studio_crypt::block::BlockSpec;
use studio_crypt::hash::HashId;
use studio_crypt::kdf as dkdf;
use studio_crypt::keytext::{self, KeyForm};
use studio_crypt::pad::Padding;
use studio_crypt::wrap::{self, RsaKey, RsaPadding};
use zeroize::Zeroizing;

use super::*;

pub(super) type Out = Result<Zeroizing<Vec<u8>>, String>;

/// The bytes `b` stands for, of `file` (the bytes the layer opens).
pub(crate) fn bytes_of(b: &Bytes, run: &Run, file: &[u8]) -> Out {
    Ok(Zeroizing::new(match b {
        Bytes::Text { text } => text.as_bytes().to_vec(),
        Bytes::Hex { hex: h } => hex::decode(h).map_err(|_| "not hex")?,
        Bytes::Role { role } => return run.role(role),
        Bytes::RolePart { role, at, len } => {
            return run
                .role_part(role, *at, *len)?
                .ok_or_else(|| "a part of a key file lies past its end".into());
        }
        Bytes::File { pos, len, .. } => pos
            .bytes(file, *len)
            .ok_or("its file bytes lie outside the file")?
            .to_vec(),
        Bytes::Name {
            prefix,
            case,
            of,
            encoding,
        } => {
            let what = match of {
                NameOf::Name => run.ctx.name,
                NameOf::Path => run.ctx.path,
            };
            let name = format!("{prefix}{what}");
            let name = match case {
                NameCase::AsIs => name,
                NameCase::Upper => name.to_uppercase(),
                NameCase::Lower => name.to_lowercase(),
            };
            if *encoding == TextEncoding::Utf8 {
                name.into_bytes()
            } else {
                let form = KeyForm::Password {
                    encoding: encoding.clone(),
                };
                keytext::read(&form, name.as_bytes(), MAX_KEY_BYTES)
                    .map_err(|_| "the name does not encode so")?
                    .to_vec()
            }
        }
        Bytes::Param { name } => run
            .params
            .iter()
            .find(|p| p.name == *name)
            .ok_or("no param has that name")?
            .value
            .as_bytes()
            .to_vec(),
        Bytes::EntryName {
            case,
            encoding,
            stored,
        } => entry_text(
            entry(run)?.name,
            *case,
            encoding.as_ref(),
            stored.as_ref(),
            None,
        )?,
        Bytes::EntryPath {
            case,
            encoding,
            stored,
            sep,
            lead,
            root,
        } => {
            let e = entry(run)?;
            let path = match root {
                Root::Keep => e.path,
                Root::Drop => e.path.get(e.root..).unwrap_or_default(),
            };
            let sep = sep.as_deref().unwrap_or("\\");
            entry_text(
                path,
                *case,
                encoding.as_ref(),
                stored.as_ref(),
                Some((sep, *lead)),
            )?
        }
        Bytes::EntryOffset { form, div, add } => form.number(entry(run)?.offset, *div, *add)?,
        Bytes::EntrySize { form, div, add } => form.number(entry(run)?.size, *div, *add)?,
        Bytes::EntryIndex { form, div, add } => form.number(entry(run)?.index, *div, *add)?,
        Bytes::RoleRow {
            role,
            len,
            at,
            rows,
        } => {
            let index = entry(run)?.index;
            let row = match rows {
                Some(0) => return Err("a key table has 1 row or more".into()),
                Some(n) => index % n,
                None => index,
            };
            let start = usize::try_from(row)
                .ok()
                .and_then(|r| r.checked_mul(*len))
                .and_then(|o| o.checked_add(*at))
                .ok_or("this entry's row lies past its key table")?;
            return run
                .role_part(role, start, *len)?
                .ok_or_else(|| "this entry's row lies past its key table".into());
        }
        Bytes::EntryTime { form, div, add } => {
            let time = entry(run)?
                .time
                .ok_or("this entry's time is not known here")?;
            form.number(time, *div, *add)?
        }
        Bytes::Concat { parts } => {
            let mut out = Zeroizing::new(Vec::new());
            for p in parts {
                out.extend_from_slice(&bytes_of(p, run, file)?);
                if out.len() > MAX_KEY_BYTES {
                    return Err(format!("key bytes are at most {MAX_KEY_BYTES}"));
                }
            }
            return Ok(out);
        }
        Bytes::Steps { steps } => return run_steps(steps, run, file, false),
        Bytes::Index { pos, len } => pos
            .bytes(
                run.ctx
                    .index
                    .ok_or("the client's data.sah is not given to this recipe")?,
                *len,
            )
            .ok_or("its data.sah bytes lie outside data.sah")?
            .to_vec(),
    }))
}

/// Text in `enc`: UTF-8, UTF-16 or a code page (WHATWG label, `cp949` its Windows name).
fn encoding_of(enc: &TextEncoding) -> Result<&'static encoding_rs::Encoding, String> {
    Ok(match enc {
        TextEncoding::Utf8 => encoding_rs::UTF_8,
        TextEncoding::Utf16Le => encoding_rs::UTF_16LE,
        TextEncoding::Utf16Be => encoding_rs::UTF_16BE,
        TextEncoding::CodePage(label) => {
            let label = match label.to_ascii_lowercase().as_str() {
                "cp949" | "uhc" => "euc-kr".to_string(),
                "cp65001" => "utf-8".to_string(),
                l => l.to_string(),
            };
            encoding_rs::Encoding::for_label(label.as_bytes()).ok_or("no such code page")?
        }
    })
}

/// `text` written in `enc` (UTF-16 by hand: `encoding_rs` encodes no UTF-16); refused when a character has no place
/// in it.
fn encode_text(text: &str, enc: &'static encoding_rs::Encoding) -> Result<Vec<u8>, String> {
    if enc == encoding_rs::UTF_16LE {
        return Ok(text.encode_utf16().flat_map(u16::to_le_bytes).collect());
    }
    if enc == encoding_rs::UTF_16BE {
        return Ok(text.encode_utf16().flat_map(u16::to_be_bytes).collect());
    }
    let (out, _, unmappable) = enc.encode(text);
    if unmappable {
        return Err("an entry's name has a character its encoding cannot write".into());
    }
    Ok(out.into_owned())
}

/// An entry's name or path (`path`: its separator and whether one leads) as a recipe reads it: its stored bytes
/// (folders split by `\\`), or, when its case or encoding is asked, decoded from `stored` (CP949 unless said), its
/// case mapped and written in `encoding` (`stored`'s unless said).
fn entry_text(
    raw: &[u8],
    case: NameCase,
    encoding: Option<&TextEncoding>,
    stored: Option<&TextEncoding>,
    path: Option<(&str, bool)>,
) -> Result<Vec<u8>, String> {
    let (sep, lead) = path.unwrap_or(("\\", false));
    if case == NameCase::AsIs && encoding.is_none() {
        // CP949's trail bytes are never `\\`: splitting the stored bytes is safe.
        let mut out = Vec::with_capacity(raw.len() + 1);
        if lead {
            out.extend_from_slice(sep.as_bytes());
        }
        for (i, part) in raw.split(|&b| b == b'\\').enumerate() {
            if i > 0 {
                out.extend_from_slice(sep.as_bytes());
            }
            out.extend_from_slice(part);
        }
        return Ok(out);
    }
    let from = match stored {
        Some(e) => encoding_of(e)?,
        None => encoding_rs::EUC_KR,
    };
    let (text, bad) = from.decode_without_bom_handling(raw);
    if bad {
        return Err("an entry's name does not read in its stored code page".into());
    }
    let mut text = text.split('\\').collect::<Vec<_>>().join(sep);
    if lead {
        text.insert_str(0, sep);
    }
    let text = match case {
        NameCase::AsIs => text,
        NameCase::Upper => text.to_uppercase(),
        NameCase::Lower => text.to_lowercase(),
    };
    let to = match encoding {
        Some(e) => encoding_of(e)?,
        None => from,
    };
    encode_text(&text, to)
}

/// The data.saf entry the run opens; refused outside a per-entry recipe.
fn entry<'a>(run: &'a Run) -> Result<&'a super::super::doc::EntryInfo<'a>, String> {
    run.ctx
        .entry
        .as_ref()
        .ok_or_else(|| "bytes of a data.saf entry are read only by a recipe for its entries".into())
}

pub(super) fn opt(
    b: &Option<Bytes>,
    run: &Run,
    file: &[u8],
) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
    b.as_ref().map(|b| bytes_of(b, run, file)).transpose()
}

/// A KDF's error, never quoting its input.
pub(super) fn kdf_err(what: &str) -> impl Fn(studio_crypt::CryptError) -> String + '_ {
    move |e| {
        let mut why = e.to_string();
        cut(&mut why, 120);
        format!("{what}: {why}")
    }
}

/// The bytes `steps` make (the `key` role's when there are none and `default_key`).
/// [`run_steps`], made once an open when the steps read nothing of `file` (a partial layer's ranges share it).
pub(crate) fn run_steps_once(steps: &[KeyStep], run: &Run, file: &[u8], default_key: bool) -> Out {
    if reads_file(steps) {
        return run_steps(steps, run, file, default_key);
    }
    let id = (steps.as_ptr() as usize, steps.len(), default_key);
    if let Some((_, k)) = run.memo.borrow().iter().find(|(i, _)| *i == id) {
        return Ok(k.clone());
    }
    let k = run_steps(steps, run, file, default_key)?;
    let mut memo = run.memo.borrow_mut();
    if memo.len() < super::MAX_KEPT {
        memo.push((id, k.clone()));
    }
    Ok(k)
}

#[cfg(test)]
thread_local! {
    /// How many times key steps ran (not taken from an open's memo), for the tests.
    pub(crate) static RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn run_steps(steps: &[KeyStep], run: &Run, file: &[u8], default_key: bool) -> Out {
    if steps.is_empty() && default_key {
        return run.role("key");
    }
    // Made once for all of a data.saf's entries when nothing of the entry goes in (M4): each run after the first takes
    // the bytes, shown its keys as if it had made them.
    let cache = run.ctx.keys.filter(|_| !reads_context(steps));
    let id = (steps.as_ptr() as usize, steps.len(), default_key);
    if let Some((k, shown)) = cache.and_then(|c| c.get(id)) {
        for key in &shown {
            run.saw_key(key);
            run.taint.add(key, super::super::leak::Kind::Derived);
        }
        return Ok(k);
    }
    let made = run_steps_made(steps, run, file)?;
    if let Some(c) = cache {
        c.keep(id, &made.0, made.1);
    }
    Ok(made.0)
}

/// What `steps` make, and the keys they showed their run.
fn run_steps_made(
    steps: &[KeyStep],
    run: &Run,
    file: &[u8],
) -> Result<super::super::budget::Made, String> {
    // Their work is charged to the open each time they run.
    let mut roles: Vec<String> = run.ctx.roles.iter().map(|(r, _)| r.clone()).collect();
    roles.extend(run.names.iter().cloned());
    let mut cost = Cost::default();
    let names = Names {
        roles: &roles,
        params: run.params,
    };
    // Steps whose cost cannot be told are not run: nothing runs uncharged.
    steps_ok(steps, &names, &mut cost, 0)?;
    super::super::budget::charge(cost.work.saturating_add(cost.rounds))?;
    #[cfg(test)]
    RUNS.with(|n| n.set(n.get() + 1));
    let mut cur = Zeroizing::new(Vec::new());
    let mut shown = Vec::new();
    // While the bytes carry a role's (by data flow), what a one-way step makes is a key of its own (what a join with
    // public bytes makes is not kept: the bytes joined are in the file).
    let mut keyed = false;
    for s in steps {
        cur = step(s, cur, run, file)?;
        if cur.len() > MAX_KEY_BYTES {
            return Err(format!("key bytes are at most {MAX_KEY_BYTES}"));
        }
        keyed = secret_after(s, keyed);
        if keyed && one_way(s) {
            run.saw_key(&cur);
            run.taint.add(&cur, super::super::leak::Kind::Derived);
            if run.ctx.keys.is_some() && shown.len() < MAX_SHOWN {
                shown.push(cur.clone());
            }
        }
    }
    Ok((cur, shown))
}

/// The keys one step list's run shows that a cache keeps for its next runs.
const MAX_SHOWN: usize = 16;

pub(super) fn joined(parts: &[&[u8]]) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(parts.concat())
}

/// One key step on `cur`; refused once the open is cancelled ([`super::super::budget::cancel_scope`]), its KDFs stopped too.
pub(super) fn step(s: &KeyStep, cur: Zeroizing<Vec<u8>>, run: &Run, file: &[u8]) -> Out {
    super::super::budget::not_cancelled()?;
    super::super::budget::with_limits(|lim| step_in(s, cur, run, file, lim))
}

#[allow(clippy::too_many_lines)] // one arm a step: splitting it would only scatter them
fn step_in(
    s: &KeyStep,
    cur: Zeroizing<Vec<u8>>,
    run: &Run,
    file: &[u8],
    lim: &studio_crypt::kdf::Limits<'_>,
) -> Out {
    Ok(match s {
        KeyStep::Bytes { bytes } => bytes_of(bytes, run, file)?,
        KeyStep::Append { bytes } => joined(&[&cur, &bytes_of(bytes, run, file)?]),
        KeyStep::Prepend { bytes } => joined(&[&bytes_of(bytes, run, file)?, &cur]),
        KeyStep::Hash {
            hash,
            before,
            after,
        } => {
            let (b, a) = (opt(before, run, file)?, opt(after, run, file)?);
            let parts = [
                b.as_deref().map_or(&[][..], |v| v),
                &cur,
                a.as_deref().map_or(&[][..], |v| v),
            ];
            Zeroizing::new(studio_crypt::hash::digest(*hash, &parts))
        }
        KeyStep::Hmac { hash, key, message } => {
            let (k, m) = match (key, message) {
                (Some(k), None) => (bytes_of(k, run, file)?, cur),
                (None, Some(m)) => (cur, bytes_of(m, run, file)?),
                _ => return Err("an HMAC step names its key or its message".into()),
            };
            Zeroizing::new(studio_crypt::hash::hmac(*hash, &k, &[&m]).map_err(kdf_err("HMAC"))?)
        }
        KeyStep::Hkdf {
            hash,
            salt,
            info,
            len,
        } => {
            let (salt, info) = (opt(salt, run, file)?, opt(info, run, file)?);
            dkdf::hkdf(
                *hash,
                &cur,
                salt.as_deref().map(|s| &s[..]),
                info.as_deref().map_or(&[][..], |v| v),
                *len,
            )
            .map_err(kdf_err("HKDF"))?
        }
        KeyStep::Pbkdf1 {
            hash,
            salt,
            rounds,
            len,
        } => dkdf::pbkdf1(*hash, &cur, &bytes_of(salt, run, file)?, *rounds, *len, lim)
            .map_err(kdf_err("PBKDF1"))?,
        KeyStep::Pbkdf2 {
            prf,
            salt,
            rounds,
            len,
        } => dkdf::pbkdf2(*prf, &cur, &bytes_of(salt, run, file)?, *rounds, *len, lim)
            .map_err(kdf_err("PBKDF2"))?,
        KeyStep::Scrypt { salt, n, r, p, len } => {
            dkdf::scrypt(&cur, &bytes_of(salt, run, file)?, *n, *r, *p, *len, lim)
                .map_err(kdf_err("scrypt"))?
        }
        KeyStep::Bcrypt { salt, cost } => {
            let salt = bytes_of(salt, run, file)?;
            let salt: &[u8; 16] = salt[..]
                .try_into()
                .map_err(|_| "a bcrypt salt is 16 bytes")?;
            dkdf::bcrypt(&cur, *cost, salt, lim).map_err(kdf_err("bcrypt"))?
        }
        KeyStep::BcryptPbkdf { salt, rounds, len } => {
            dkdf::bcrypt_pbkdf(&cur, &bytes_of(salt, run, file)?, *rounds, *len, lim)
                .map_err(kdf_err("bcrypt_pbkdf"))?
        }
        KeyStep::Argon2 {
            params,
            salt,
            secret,
            ad,
            len,
        } => {
            let (secret, ad) = (opt(secret, run, file)?, opt(ad, run, file)?);
            dkdf::argon2(
                params,
                &cur,
                &bytes_of(salt, run, file)?,
                secret.as_deref().map(|s| &s[..]),
                ad.as_deref().map(|s| &s[..]),
                *len,
                lim,
            )
            .map_err(kdf_err("Argon2"))?
        }
        KeyStep::Evp {
            hash,
            salt,
            count,
            len,
        } => evp(
            *hash,
            &cur,
            opt(salt, run, file)?.as_deref().map(|s| &s[..]),
            *count,
            *len,
        )?,
        KeyStep::Xor { with } => cycle(&cur, &bytes_of(with, run, file)?, |a, b| a ^ b)?,
        KeyStep::Add { with } => cycle(&cur, &bytes_of(with, run, file)?, u8::wrapping_add)?,
        KeyStep::Rotate { bits } => Zeroizing::new(
            cur.iter()
                .map(|b| b.rotate_left(u32::from(*bits)))
                .collect(),
        ),
        KeyStep::Reverse => Zeroizing::new(cur.iter().rev().copied().collect()),
        KeyStep::ByteSwap { width } => {
            if *width == 0 || !cur.len().is_multiple_of(*width) {
                return Err("a byte swap takes whole words".into());
            }
            let mut v = cur;
            v.chunks_mut(*width).for_each(<[u8]>::reverse);
            v
        }
        KeyStep::Take { from, to } => Zeroizing::new(
            cur.get(*from..*to)
                .ok_or("a take reaches past the bytes")?
                .to_vec(),
        ),
        KeyStep::Slice { at, len } => Zeroizing::new(
            cur.get(*at..at.saturating_add(*len))
                .ok_or("a slice reaches past the bytes")?
                .to_vec(),
        ),
        KeyStep::Field { pointer, ini } => field(&cur, pointer.as_deref(), ini.as_deref())?,
        KeyStep::Concat { roles } => {
            let mut out = Zeroizing::new(Vec::new());
            for r in roles {
                out.extend_from_slice(&run.role(r)?);
            }
            out
        }
        KeyStep::Interleave { roles, unit } => {
            let all = roles
                .iter()
                .map(|r| run.role(r))
                .collect::<Result<Vec<_>, _>>()?;
            let n = all.first().map_or(0, |a| a.len());
            let unit = (*unit).max(1);
            if all.iter().any(|a| a.len() != n) || !n.is_multiple_of(unit) {
                return Err("interleaved roles are of one length, a whole number of units".into());
            }
            Zeroizing::new(
                (0..n / unit)
                    .flat_map(|i| all.iter().flat_map(move |a| &a[i * unit..(i + 1) * unit]))
                    .copied()
                    .collect(),
            )
        }
        KeyStep::Read { form } => keytext::read(form, &cur, MAX_KEY_BYTES)
            .map_err(|_| "the bytes do not read in that form")?,
        KeyStep::Unwrap {
            algo,
            with,
            key,
            password,
            label,
            len,
        } => unwrap(
            *algo,
            &match key.is_empty() {
                true => run.role(with)?,
                false => run_steps(key, run, file, false)?,
            },
            password.as_deref(),
            label.as_ref(),
            *len,
            &cur,
            run,
            file,
        )?,
        KeyStep::Decrypt {
            cipher,
            mode,
            key,
            iv,
            padding,
            tag_len,
        } => {
            let r = decrypt_recipe(cipher, *mode, *padding, *tag_len);
            let k = run_steps(key, run, file, false)?;
            let mut sealed = vec![0u8; r.header];
            if !iv.is_empty() {
                let iv = run_steps(iv, run, file, false)?;
                sealed.copy_from_slice(
                    iv.get(..r.header)
                        .ok_or("its IV steps make too few bytes")?,
                );
            }
            sealed.extend_from_slice(&cur);
            r.decrypt(&sealed, &k, None)
                .ok_or("a decrypt step does not decrypt (a wrong key)")?
        }
        KeyStep::Encrypt { cipher, key } => {
            let k = run_steps(key, run, file, false)?;
            let b = studio_crypt::block::new_block(cipher, &k)
                .map_err(|_| "an encrypt step's key does not fit its cipher")?;
            let mut out = cur;
            studio_crypt::mode::ecb_encrypt(b.as_ref(), &mut out)
                .map_err(|_| "an encrypt step takes whole blocks")?;
            out
        }
        KeyStep::Fnv1a { bits, form } => {
            let n = match bits {
                32 => u64::from(fnv1a32(&cur)),
                _ => fnv1a64(&cur),
            };
            let form = form.unwrap_or(match bits {
                32 => IntForm::U32le,
                _ => IntForm::U64le,
            });
            Zeroizing::new(form.bytes(n)?)
        }
        KeyStep::Repeat { times, steps } => {
            let mut out = cur;
            for _ in 0..*times {
                for s in steps {
                    out = step(s, out, run, file)?;
                    if out.len() > MAX_KEY_BYTES {
                        return Err(format!("key bytes are at most {MAX_KEY_BYTES}"));
                    }
                }
            }
            out
        }
    })
}

/// The recipe a decrypt step runs: the IV (if any) before the bytes, a tag after them.
pub(super) fn decrypt_recipe(
    cipher: &BlockSpec,
    mode: Mode,
    padding: Option<Padding>,
    tag_len: Option<usize>,
) -> Recipe {
    let mut r = Recipe {
        mode,
        cipher: cipher.clone(),
        tag_len,
        ..Recipe::default()
    };
    if mode.whole_blocks() {
        r.padding = Some(padding.unwrap_or(Padding::Pkcs7));
    }
    let iv = r.iv_len();
    if iv > 0 {
        r.iv = Iv::At { pos: Pos::start(0) };
        r.header = iv;
    }
    if r.aead() {
        r.tag = Some(Pos::end(r.tag_len()));
        r.trailer = r.tag_len();
    }
    r
}

/// `EVP_BytesToKey`: `studio_crypt`'s for no salt or OpenSSL's 8 bytes; for a salt of any other length (none
/// included) the same rule by hand: `D_i = H^count(D_{i-1} || pass || salt)`, its work bounded and charged as
/// studio-crypt's is.
pub(super) fn evp(hash: HashId, pass: &[u8], salt: Option<&[u8]>, count: u32, len: usize) -> Out {
    let salt8 = match salt {
        None => None,
        Some(s) => match <[u8; 8]>::try_from(s) {
            Ok(s) => Some(s),
            Err(_) => return evp_any_salt(hash, pass, s, count, len),
        },
    };
    let (key, _) = super::super::budget::with_limits(|lim| {
        dkdf::evp_bytes_to_key(hash, pass, salt8, count, len, 0, lim)
    })
    .map_err(kdf_err("EVP_BytesToKey"))?;
    Ok(key)
}

fn evp_any_salt(hash: HashId, pass: &[u8], salt: &[u8], count: u32, len: usize) -> Out {
    if hash == HashId::Crc32 || count == 0 {
        return Err("EVP_BytesToKey takes a hash and 1 round or more".into());
    }
    let blocks = len.div_ceil(studio_crypt::hash::output_len(hash).max(1)) as u64;
    let work = blocks
        .checked_mul(u64::from(count))
        .and_then(|w| w.checked_mul(dkdf::weights::hash_call(hash)))
        .filter(|w| *w <= LIMITS.max_iterations)
        .ok_or("its EVP_BytesToKey is more work than a key step may take")?;
    super::super::budget::charge(work)?;
    let mut out = Zeroizing::new(Vec::with_capacity(len + 64));
    let mut last = Zeroizing::new(Vec::new());
    while out.len() < len {
        last = Zeroizing::new(studio_crypt::hash::digest(hash, &[&last, pass, salt]));
        for _ in 1..count {
            last = Zeroizing::new(studio_crypt::hash::digest(hash, &[&last]));
        }
        super::super::budget::not_cancelled()?;
        out.extend_from_slice(&last);
    }
    out.truncate(len);
    Ok(out)
}

pub(super) fn cycle(data: &[u8], with: &[u8], f: impl Fn(u8, u8) -> u8) -> Out {
    if with.is_empty() {
        return Err("an empty pattern".into());
    }
    Ok(Zeroizing::new(
        data.iter()
            .zip(with.iter().cycle())
            .map(|(&a, &b)| f(a, b))
            .collect(),
    ))
}

/// A field of a JSON or INI key file.
/// The largest RSA key an unwrap uses: a private-key operation's time grows with the cube of its size.
pub(super) const MAX_RSA_BITS: usize = 8192;

pub(super) fn field(file: &[u8], pointer: Option<&str>, ini: Option<&str>) -> Out {
    let text = std::str::from_utf8(file).map_err(|_| "a key file read by field is text")?;
    let text = text.trim_start_matches('\u{feff}');
    let found = match (pointer, ini) {
        (Some(p), None) => return super::json::field(file, p),
        (None, Some(path)) => {
            let (section, key) = path.rsplit_once('.').unwrap_or(("", path));
            let mut current = String::new();
            let mut found = None;
            for line in text.lines().map(str::trim) {
                if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                    current = name.trim().to_string();
                } else if let Some((k, v)) = line.split_once('=')
                    && current.eq_ignore_ascii_case(section)
                    && k.trim().eq_ignore_ascii_case(key)
                {
                    found = Some(Zeroizing::new(v.trim().trim_matches('"').to_string()));
                    break;
                }
            }
            found.ok_or("the key file has no such field")?
        }
        _ => return Err("a field step names a JSON pointer or an INI key".into()),
    };
    Ok(Zeroizing::new(found.as_bytes().to_vec()))
}

/// FNV-1a, 32 bits (offset basis 0x811c9dc5, prime 0x01000193).
pub(crate) fn fnv1a32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5u32, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// FNV-1a, 64 bits (offset basis 0xcbf29ce484222325, prime 0x100000001b3).
pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn unwrap(
    algo: UnwrapAlgo,
    kek: &[u8],
    password: Option<&str>,
    label: Option<&Bytes>,
    len: Option<usize>,
    wrapped: &[u8],
    run: &Run,
    file: &[u8],
) -> Out {
    let pw = password.map(|p| run.role(p)).transpose()?;
    let label = label.map(|l| bytes_of(l, run, file)).transpose()?;
    let tag = [algo as u8];
    let want = len.map_or(0, |n| n as u64 + 1).to_le_bytes();
    // The cache's key: a digest of all the unwrap reads and the length asked, never kept or shown itself.
    let mut parts: Vec<&[u8]> = vec![&tag, &want, kek, wrapped];
    parts.extend(pw.as_deref().map(|p| &p[..]));
    parts.extend(label.as_deref().map(|l| &l[..]));
    let digest = Zeroizing::new(studio_crypt::hash::digest(HashId::Sha256, &parts));
    let id = Zeroizing::new(<[u8; 32]>::try_from(&digest[..]).unwrap_or([0; 32]));
    if let Some((_, k)) = run.cache.borrow().iter().find(|(i, _)| **i == *id) {
        return Ok(k.clone());
    }
    let wrong = |_| "it does not unwrap (a wrong key, or not wrapped so)".to_string();
    let out = match algo.rsa() {
        None if algo == UnwrapAlgo::AesKw => wrap::aes_kw_unwrap(kek, wrapped).map_err(wrong)?,
        None => wrap::aes_kwp_unwrap(kek, wrapped).map_err(wrong)?,
        Some(padding) => {
            let key = match &pw {
                Some(pw) => RsaKey::from_der_encrypted(kek, pw)
                    .or_else(|_| RsaKey::from_pem_encrypted(kek, pw)),
                None => RsaKey::from_der(kek).or_else(|_| RsaKey::from_pem(kek)),
            }
            .map_err(|_| "its private key does not read (or its password is wrong)")?;
            if key.bits() > MAX_RSA_BITS {
                return Err(format!("an RSA key is at most {MAX_RSA_BITS} bits"));
            }
            // Its steps were charged as if 4096 bits when they began: a larger key pays the rest.
            super::super::budget::charge(rsa_work(key.bits()).saturating_sub(rsa_work(4096)))?;
            let label = label.as_deref().map(|l| &l[..]);
            let out = wrap::rsa_unwrap(&key, padding, label, wrapped).map_err(wrong)?;
            // PKCS#1 v1.5 gives bytes under any key: only the length it must have tells a wrong one.
            if padding == RsaPadding::Pkcs1v15 && Some(out.len()) != len {
                return Err(
                    "it does not unwrap to a key of the length said (a wrong private key)".into(),
                );
            }
            out
        }
    };
    if len.is_some_and(|n| n != out.len()) {
        return Err("it does not unwrap to a key of the length said".into());
    }
    let mut cache = run.cache.borrow_mut();
    if cache.len() < super::MAX_KEPT {
        cache.push((id, out.clone()));
    }
    Ok(out)
}
