//! Key steps checked before they run: what they name, their work in all, and what they read.

use studio_crypt::hash::HashId;
use studio_crypt::kdf::weights;

use super::*;

/// What a list of steps may name: the roles and params a recipe has.
pub(crate) struct Names<'a> {
    pub roles: &'a [String],
    pub params: &'a [Param],
}

pub(crate) fn bytes_ok(b: &Bytes, names: &Names) -> Result<(), String> {
    bytes_ok_at(b, names, 0)
}

/// The most parts a `concat` byte source joins.
const MAX_PARTS: usize = 16;
/// How far into its key file a part of one may start.
const MAX_ROLE_AT: usize = 1 << 20;

/// [`bytes_ok`] for a source `depth` deep in nested sources and steps.
pub(crate) fn bytes_ok_at(b: &Bytes, names: &Names, depth: usize) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!(
            "byte sources and steps nest at most {MAX_DEPTH} deep"
        ));
    }
    match b {
        Bytes::Text { text } => text_ok(text, "a text"),
        Bytes::Hex { hex: h } => {
            text_ok(h, "a hex string")?;
            hex::decode(h)
                .map(|_| ())
                .map_err(|_| "a hex string holds pairs of hex digits".into())
        }
        Bytes::Role { role } => role_ok(role, names),
        Bytes::RoleRow {
            role,
            len,
            at,
            rows,
        } => {
            if *len == 0 || *len > MAX_KEY_BYTES || *at > MAX_ROLE_AT || *rows == Some(0) {
                return Err(format!(
                    "a key table's row is 1 to {MAX_KEY_BYTES} bytes, from within its file's first MiB, of 1 row or \
                     more"
                ));
            }
            role_ok(role, names)
        }
        Bytes::RolePart { role, at, len } => {
            if *len == 0 || *len > MAX_KEY_BYTES || *at > MAX_ROLE_AT {
                return Err(format!(
                    "a part of a key file is 1 to {MAX_KEY_BYTES} bytes, within its first MiB"
                ));
            }
            role_ok(role, names)
        }
        Bytes::File { pos, len, .. } if pos.at <= MAX_OFFSET && (1..=MAX_OFFSET).contains(len) => {
            Ok(())
        }
        Bytes::File { .. } => Err(format!(
            "file bytes are 1 to {MAX_OFFSET} bytes within {MAX_OFFSET} of an end"
        )),
        Bytes::Name { prefix, .. } => text_ok(prefix, "a name's prefix"),
        Bytes::Param { name } if names.params.iter().any(|p| p.name == *name) => Ok(()),
        Bytes::Param { .. } => Err("a param step names one of the recipe's params".into()),
        Bytes::EntryName { .. }
        | Bytes::EntryPath { sep: None, .. }
        | Bytes::EntryOffset {
            div: None | Some(1..),
            ..
        }
        | Bytes::EntrySize {
            div: None | Some(1..),
            ..
        }
        | Bytes::EntryIndex {
            div: None | Some(1..),
            ..
        }
        | Bytes::EntryTime {
            div: None | Some(1..),
            ..
        } => Ok(()),
        Bytes::EntryPath { sep: Some(s), .. } if (1..=8).contains(&s.len()) => Ok(()),
        Bytes::EntryPath { .. } => Err("a path's separator is 1 to 8 bytes".into()),
        Bytes::EntryOffset { .. }
        | Bytes::EntrySize { .. }
        | Bytes::EntryIndex { .. }
        | Bytes::EntryTime { .. } => Err("a number is divided by 1 or more".into()),
        Bytes::Concat { parts } if (2..=MAX_PARTS).contains(&parts.len()) => parts
            .iter()
            .try_for_each(|p| bytes_ok_at(p, names, depth + 1)),
        Bytes::Concat { .. } => Err(format!("a concat source joins 2 to {MAX_PARTS} sources")),
        Bytes::Steps { steps } if steps.is_empty() => {
            Err("a steps source has 1 step or more".into())
        }
        // Their work is charged when they run; here each list is held to a recipe's bound by itself.
        Bytes::Steps { steps } => steps_ok(steps, names, &mut Cost::default(), depth + 1),
        Bytes::Index { pos, len } if pos.at <= MAX_OFFSET && (1..=MAX_OFFSET).contains(len) => {
            Ok(())
        }
        Bytes::Index { .. } => Err(format!(
            "data.sah bytes are 1 to {MAX_OFFSET} bytes within {MAX_OFFSET} of an end"
        )),
    }
}

/// `b` and every source within it (a concat's parts, a steps source's own).
pub(crate) fn each_source<'a>(b: &'a Bytes, f: &mut impl FnMut(&'a Bytes)) {
    f(b);
    match b {
        Bytes::Concat { parts } => parts.iter().for_each(|p| each_source(p, f)),
        Bytes::Steps { steps } => each_bytes(steps, f),
        _ => {}
    }
}

pub(super) fn role_ok(role: &str, names: &Names) -> Result<(), String> {
    if names.roles.iter().any(|r| r == role) {
        return Ok(());
    }
    let mut role = role.to_string();
    cut(&mut role, 40);
    Err(format!("no role is named {role:?}"))
}

/// The work and memory of a list of steps, as `studio_crypt` weighs them, and the PBKDF2 rounds.
#[derive(Default, Clone, Copy)]
pub(crate) struct Cost {
    pub work: u64,
    pub rounds: u64,
}

/// Every step checked against its bounds, its cost added to `cost`; `depth` how deep in decrypt steps it lies.
pub(crate) fn steps_ok(
    steps: &[KeyStep],
    names: &Names,
    cost: &mut Cost,
    depth: usize,
) -> Result<(), String> {
    if steps.len() > MAX_STEPS {
        return Err(format!("at most {MAX_STEPS} steps"));
    }
    if depth > MAX_DEPTH {
        return Err(format!("decrypt steps nest at most {MAX_DEPTH} deep"));
    }
    for s in steps {
        step_ok(s, names, cost, depth)?;
    }
    cost_ok(cost)
}

/// The work of one RSA private-key operation of `bits`: it grows with the cube of the modulus (2048 bits, about
/// 1.5 ms).
pub(crate) fn rsa_work(bits: usize) -> u64 {
    let k = (bits as u64).div_ceil(1024);
    k.saturating_mul(k).saturating_mul(k).saturating_mul(2000)
}

/// Whether a recipe's work in all is within its bounds.
pub(crate) fn cost_ok(cost: &Cost) -> Result<(), String> {
    if cost.work > LIMITS.max_iterations {
        return Err("its key steps are more work than a recipe may take".into());
    }
    if cost.rounds > u64::from(MAX_ROUNDS) {
        return Err(format!(
            "a recipe's PBKDF2 steps take {MAX_ROUNDS} rounds in all"
        ));
    }
    Ok(())
}

pub(super) fn len_ok(len: usize) -> Result<(), String> {
    if (1..=MAX_KEY_BYTES).contains(&len) {
        Ok(())
    } else {
        Err(format!("a step gives 1 to {MAX_KEY_BYTES} bytes"))
    }
}

#[allow(clippy::too_many_lines)] // one arm a step
pub(super) fn step_ok(
    s: &KeyStep,
    names: &Names,
    cost: &mut Cost,
    depth: usize,
) -> Result<(), String> {
    let all = |bs: &[&Option<Bytes>]| -> Result<(), String> {
        bs.iter()
            .copied()
            .flatten()
            .try_for_each(|b| bytes_ok_at(b, names, depth))
    };
    let blocks =
        |len: usize, hash: HashId| len.div_ceil(studio_crypt::hash::output_len(hash).max(1)) as u64;
    let mem = |bytes: u64| -> Result<(), String> {
        if bytes > LIMITS.max_memory_bytes {
            return Err("a step needs more memory than a recipe may take".into());
        }
        Ok(())
    };
    match s {
        KeyStep::Bytes { bytes }
        | KeyStep::Append { bytes }
        | KeyStep::Prepend { bytes }
        | KeyStep::Xor { with: bytes }
        | KeyStep::Add { with: bytes } => bytes_ok_at(bytes, names, depth)?,
        KeyStep::Hash {
            hash,
            before,
            after,
        } => {
            all(&[before, after])?;
            cost.work = cost.work.saturating_add(1);
            let _ = hash;
        }
        KeyStep::Hmac { hash, key, message } => {
            if key.is_some() == message.is_some() || *hash == HashId::Crc32 {
                return Err(
                    "an HMAC step names its key or its message, and a hash that is not CRC-32"
                        .into(),
                );
            }
            all(&[key, message])?;
        }
        KeyStep::Hkdf {
            hash,
            salt,
            info,
            len,
        } => {
            all(&[salt, info])?;
            if *hash == HashId::Crc32
                || *len == 0
                || *len > (255 * studio_crypt::hash::output_len(*hash)).min(MAX_KEY_BYTES)
            {
                return Err(
                    "HKDF gives 1 to 255 of its hash's outputs, within a key's bound".into(),
                );
            }
        }
        KeyStep::Pbkdf1 {
            hash,
            salt,
            rounds,
            len,
        } => {
            bytes_ok_at(salt, names, depth)?;
            if !matches!(hash, HashId::Md5 | HashId::Sha1)
                || *len > studio_crypt::hash::output_len(*hash)
                || *len == 0
            {
                return Err("PBKDF1 is MD5's or SHA-1's, at most one digest long".into());
            }
            rounds_ok(*rounds)?;
            cost.work = cost
                .work
                .saturating_add(u64::from(*rounds).saturating_mul(weights::hmac_round(*hash)));
        }
        KeyStep::Pbkdf2 {
            prf,
            salt,
            rounds,
            len,
        } => {
            bytes_ok_at(salt, names, depth)?;
            len_ok(*len)?;
            rounds_ok(*rounds)?;
            if *prf == HashId::Crc32 {
                return Err("PBKDF2 takes the HMAC of a hash, not CRC-32".into());
            }
            cost.rounds = cost.rounds.saturating_add(u64::from(*rounds));
            cost.work = cost.work.saturating_add(
                blocks(*len, *prf)
                    .saturating_mul(u64::from(*rounds))
                    .saturating_mul(weights::hmac_round(*prf)),
            );
        }
        KeyStep::Scrypt { salt, n, r, p, len } => {
            bytes_ok_at(salt, names, depth)?;
            len_ok(*len)?;
            if *n < 2 || !n.is_power_of_two() || *r == 0 || *p == 0 {
                return Err("scrypt takes N a power of two from 2, r and p from 1".into());
            }
            mem(n
                .saturating_add(u64::from(*p))
                .saturating_add(2)
                .saturating_mul(128)
                .saturating_mul(u64::from(*r)))?;
            cost.work = cost.work.saturating_add(
                n.saturating_mul(u64::from(*r))
                    .saturating_mul(u64::from(*p))
                    .saturating_mul(weights::SCRYPT),
            );
        }
        KeyStep::Bcrypt { salt, cost: c } => {
            bytes_ok_at(salt, names, depth)?;
            if !(4..=31).contains(c) {
                return Err("bcrypt's cost is 4 to 31".into());
            }
            cost.work = cost
                .work
                .saturating_add((1u64 << c).saturating_mul(weights::BCRYPT));
        }
        KeyStep::BcryptPbkdf { salt, rounds, len } => {
            bytes_ok_at(salt, names, depth)?;
            if *rounds == 0 || *len == 0 || *len > 1024 {
                return Err("bcrypt_pbkdf takes 1 round or more and gives 1 to 1024 bytes".into());
            }
            cost.work = cost.work.saturating_add(
                (len.div_ceil(32) as u64)
                    .saturating_mul(u64::from(*rounds))
                    .saturating_mul(weights::BCRYPT_PBKDF),
            );
        }
        KeyStep::Argon2 {
            params,
            salt,
            secret,
            ad,
            len,
        } => {
            bytes_ok_at(salt, names, depth)?;
            all(&[secret, ad])?;
            if *len < 4 || *len > MAX_KEY_BYTES || params.iterations == 0 || params.parallelism == 0
            {
                return Err(
                    "Argon2 gives 4 bytes or more, in 1 pass or more, on 1 lane or more".into(),
                );
            }
            mem(u64::from(params.memory_kib).saturating_mul(1024))?;
            cost.work = cost.work.saturating_add(
                u64::from(params.memory_kib)
                    .saturating_mul(u64::from(params.iterations))
                    .saturating_mul(weights::ARGON2),
            );
        }
        KeyStep::Evp {
            hash,
            salt,
            count,
            len,
        } => {
            all(&[salt])?;
            len_ok(*len)?;
            if *hash == HashId::Crc32 || *count == 0 {
                return Err("EVP_BytesToKey takes a hash and 1 round or more".into());
            }
            rounds_ok(*count)?;
            cost.work = cost
                .work
                .saturating_add(blocks(*len, *hash).saturating_mul(u64::from(*count)));
        }
        KeyStep::Rotate { bits } if *bits < 8 => {}
        KeyStep::Rotate { .. } => return Err("a rotation is 0 to 7 bits".into()),
        KeyStep::ByteSwap { width: 2 | 4 | 8 } | KeyStep::Reverse | KeyStep::Read { .. } => {}
        KeyStep::ByteSwap { .. } => return Err("a byte swap is of 2, 4 or 8 bytes".into()),
        KeyStep::Take { from, to } if from < to && *to <= MAX_KEY_BYTES => {}
        KeyStep::Take { .. } => {
            return Err(format!(
                "take bytes `from` before `to`, within {MAX_KEY_BYTES}"
            ));
        }
        KeyStep::Slice { at, len } if *len > 0 && at.saturating_add(*len) <= MAX_KEY_BYTES => {}
        KeyStep::Slice { .. } => {
            return Err(format!("a slice is 1 byte or more, within {MAX_KEY_BYTES}"));
        }
        KeyStep::Field { pointer, ini } => {
            let path = match (pointer, ini) {
                (Some(p), None) if p.is_empty() || p.starts_with('/') => p,
                (None, Some(i)) if !i.is_empty() => i,
                _ => {
                    return Err("a field step names a JSON pointer (from `/`) or an INI key".into());
                }
            };
            text_ok(path, "a field's path")?;
        }
        KeyStep::Concat { roles } | KeyStep::Interleave { roles, .. } => {
            if roles.is_empty() || roles.len() > 8 {
                return Err("roles are joined 1 to 8 at a time".into());
            }
            if let KeyStep::Interleave { unit, .. } = s
                && !(1..=MAX_KEY_BYTES).contains(unit)
            {
                return Err("roles are interleaved 1 byte or more at a time".into());
            }
            roles.iter().try_for_each(|r| role_ok(r, names))?;
        }
        KeyStep::Unwrap {
            algo,
            with,
            key,
            password,
            label,
            len,
        } => {
            match (with.is_empty(), key.is_empty()) {
                (false, true) => role_ok(with, names)?,
                (true, false) => steps_ok(key, names, cost, depth + 1)?,
                _ => return Err("an unwrap's key is a role (`with`) or made by `key` steps".into()),
            }
            if let Some(p) = password {
                role_ok(p, names)?;
            }
            all(&[label])?;
            if algo.rsa().is_none() && (password.is_some() || label.is_some()) {
                return Err("only an RSA unwrap takes a password or a label".into());
            }
            if *algo == UnwrapAlgo::RsaPkcs1 && len.is_none() {
                return Err(
                    "an RSA PKCS#1 v1.5 unwrap says the key's length (a wrong key is told by it)"
                        .into(),
                );
            }
            if let Some(n) = len {
                len_ok(*n)?;
            }
            // An encrypted private key's PBES2 is bounded by studio_crypt's limits when it is read; the private-key
            // operation is counted at 4096 bits (its own size is charged when it runs).
            if algo.rsa().is_some() {
                cost.work = cost.work.saturating_add(rsa_work(4096));
            }
            cost.work = cost.work.saturating_add(if password.is_some() {
                LIMITS.max_iterations / 4
            } else {
                0
            });
        }
        KeyStep::Decrypt {
            cipher,
            mode,
            key,
            iv,
            padding,
            tag_len,
        } => {
            if *mode == Mode::Stream {
                return Err("a decrypt step takes a block cipher's mode".into());
            }
            if key.is_empty() {
                return Err("a decrypt step makes its key".into());
            }
            let r = decrypt_recipe(cipher, *mode, *padding, *tag_len);
            r.check().map_err(|e| format!("a decrypt step: {e}"))?;
            steps_ok(key, names, cost, depth + 1)?;
            steps_ok(iv, names, cost, depth + 1)?;
        }
        KeyStep::Encrypt { cipher, key } => {
            if key.is_empty() {
                return Err("an encrypt step makes its key".into());
            }
            cipher
                .check()
                .map_err(|e| format!("an encrypt step: {e}"))?;
            steps_ok(key, names, cost, depth + 1)?;
        }
        KeyStep::Fnv1a { bits: 32 | 64, .. } => {}
        KeyStep::Fnv1a { .. } => return Err("FNV-1a is of 32 or 64 bits".into()),
        KeyStep::Repeat { times, steps } => {
            rounds_ok(*times)?;
            if steps.is_empty() {
                return Err("a repeat runs 1 step or more".into());
            }
            let mut inner = Cost::default();
            steps_ok(steps, names, &mut inner, depth + 1)?;
            cost.work = cost
                .work
                .saturating_add(inner.work.saturating_mul(u64::from(*times)));
            cost.rounds = cost.rounds.saturating_add(
                inner
                    .rounds
                    .saturating_add(1)
                    .saturating_mul(u64::from(*times)),
            );
        }
    }
    Ok(())
}

pub(super) fn rounds_ok(rounds: u32) -> Result<(), String> {
    if (1..=MAX_ROUNDS).contains(&rounds) {
        Ok(())
    } else {
        Err(format!("a step takes 1 to {MAX_ROUNDS} rounds"))
    }
}

/// Whether the bytes `b` gives carry a role's (a concat's part, a steps source's steps by data flow).
pub(crate) fn mentions_role(b: &Bytes) -> bool {
    match b {
        Bytes::Role { .. } | Bytes::RolePart { .. } | Bytes::RoleRow { .. } => true,
        Bytes::Concat { parts } => parts.iter().any(mentions_role),
        Bytes::Steps { steps } => tainted(steps, false),
        _ => false,
    }
}

/// Whether the bytes `steps` make carry a role's bytes (none and `default_key`: the `key` role's own), by following
/// them through each step ([`secret_after`]).
pub(crate) fn tainted(steps: &[KeyStep], default_key: bool) -> bool {
    if steps.is_empty() {
        return default_key;
    }
    steps.iter().fold(false, |cur, s| secret_after(s, cur))
}

/// Whether the bytes a step makes carry a role's, `cur` saying whether the bytes it works on do: a `bytes` step puts
/// its own in place of them; a take, slice or reshape keeps what they were; every other step adds what it takes in
/// (its operand, key, salt, message, parts, or the key and IV it decrypts with) to them.
pub(crate) fn secret_after(s: &KeyStep, cur: bool) -> bool {
    let any = |bs: &[&Option<Bytes>]| bs.iter().copied().flatten().any(mentions_role);
    let takes_in = match s {
        KeyStep::Bytes { bytes } => return mentions_role(bytes),
        KeyStep::Append { bytes }
        | KeyStep::Prepend { bytes }
        | KeyStep::Xor { with: bytes }
        | KeyStep::Add { with: bytes } => mentions_role(bytes),
        KeyStep::Hash { before, after, .. } => any(&[before, after]),
        KeyStep::Hmac { key, message, .. } => any(&[key, message]),
        KeyStep::Hkdf { salt, info, .. } => any(&[salt, info]),
        KeyStep::Pbkdf1 { salt, .. }
        | KeyStep::Pbkdf2 { salt, .. }
        | KeyStep::Scrypt { salt, .. }
        | KeyStep::Bcrypt { salt, .. }
        | KeyStep::BcryptPbkdf { salt, .. } => mentions_role(salt),
        KeyStep::Argon2 {
            salt, secret, ad, ..
        } => mentions_role(salt) || any(&[secret, ad]),
        KeyStep::Evp { salt, .. } => any(&[salt]),
        KeyStep::Rotate { .. }
        | KeyStep::Reverse
        | KeyStep::ByteSwap { .. }
        | KeyStep::Take { .. }
        | KeyStep::Slice { .. }
        | KeyStep::Field { .. }
        | KeyStep::Read { .. } => false,
        KeyStep::Concat { roles } | KeyStep::Interleave { roles, .. } => !roles.is_empty(),
        KeyStep::Unwrap { with, key, .. } => !with.is_empty() || tainted(key, false),
        KeyStep::Decrypt { key, iv, .. } => tainted(key, false) || tainted(iv, false),
        KeyStep::Encrypt { key, .. } => tainted(key, false),
        KeyStep::Fnv1a { .. } => false,
        KeyStep::Repeat { steps, .. } => {
            let once = steps.iter().fold(cur, |c, s| secret_after(s, c));
            return steps.iter().fold(once, |c, s| secret_after(s, c)) || once;
        }
    };
    cur || takes_in
}

/// Whether a step is a hash or KDF: what it makes tells nothing of what it was given.
pub(crate) fn digests(s: &KeyStep) -> bool {
    if let KeyStep::Repeat { steps, .. } = s {
        return steps.last().is_some_and(digests);
    }
    matches!(
        s,
        KeyStep::Hash { .. }
            | KeyStep::Hmac { .. }
            | KeyStep::Hkdf { .. }
            | KeyStep::Pbkdf1 { .. }
            | KeyStep::Pbkdf2 { .. }
            | KeyStep::Scrypt { .. }
            | KeyStep::Bcrypt { .. }
            | KeyStep::BcryptPbkdf { .. }
            | KeyStep::Argon2 { .. }
            | KeyStep::Evp { .. }
    )
}

/// Whether what a step makes is a key of its own, not its input joined or reshaped: a hash or KDF, an unwrap, a
/// decrypt.
pub(crate) fn one_way(s: &KeyStep) -> bool {
    digests(s)
        || matches!(
            s,
            KeyStep::Unwrap { .. } | KeyStep::Decrypt { .. } | KeyStep::Encrypt { .. }
        )
}

/// Bytes a file can show (an IV) made from a key's bytes must pass through a digest or KDF last (but for takes and
/// slices): otherwise the key itself could be shown.
pub(crate) fn digested_ok(steps: &[KeyStep], what: &str) -> Result<(), String> {
    let last = steps
        .iter()
        .rfind(|s| !matches!(s, KeyStep::Take { .. } | KeyStep::Slice { .. }));
    let digested = last.is_some_and(digests);
    if tainted(steps, false) && !digested {
        return Err(format!(
            "{what} made from a role's key bytes ends in a hash or KDF step"
        ));
    }
    Ok(())
}

/// Every byte source the steps read, decrypt steps' own included.
pub(crate) fn each_bytes<'a>(steps: &'a [KeyStep], f: &mut impl FnMut(&'a Bytes)) {
    for s in steps {
        let some = |bs: [&'a Option<Bytes>; 2]| bs.into_iter().flatten().collect::<Vec<_>>();
        let found: Vec<&'a Bytes> = match s {
            KeyStep::Bytes { bytes }
            | KeyStep::Append { bytes }
            | KeyStep::Prepend { bytes }
            | KeyStep::Xor { with: bytes }
            | KeyStep::Add { with: bytes }
            | KeyStep::Pbkdf1 { salt: bytes, .. }
            | KeyStep::Pbkdf2 { salt: bytes, .. }
            | KeyStep::Scrypt { salt: bytes, .. }
            | KeyStep::Bcrypt { salt: bytes, .. }
            | KeyStep::BcryptPbkdf { salt: bytes, .. } => vec![bytes],
            KeyStep::Hash { before, after, .. } => some([before, after]),
            KeyStep::Hmac { key, message, .. } => some([key, message]),
            KeyStep::Hkdf { salt, info, .. } => some([salt, info]),
            KeyStep::Argon2 {
                salt, secret, ad, ..
            } => std::iter::once(salt).chain(some([secret, ad])).collect(),
            KeyStep::Evp { salt: b, .. } => some([b, &None]),
            KeyStep::Unwrap { label, key, .. } => {
                each_bytes(key, f);
                some([label, &None])
            }
            KeyStep::Decrypt { key, iv, .. } => {
                each_bytes(key, f);
                each_bytes(iv, f);
                Vec::new()
            }
            KeyStep::Encrypt { key: steps, .. } | KeyStep::Repeat { steps, .. } => {
                each_bytes(steps, f);
                Vec::new()
            }
            KeyStep::Fnv1a { .. } => Vec::new(),
            KeyStep::Rotate { .. }
            | KeyStep::Reverse
            | KeyStep::ByteSwap { .. }
            | KeyStep::Take { .. }
            | KeyStep::Slice { .. }
            | KeyStep::Field { .. }
            | KeyStep::Read { .. }
            | KeyStep::Concat { .. }
            | KeyStep::Interleave { .. } => Vec::new(),
        };
        found.into_iter().for_each(|b| each_source(b, f));
    }
}

/// Whether the steps read the bytes they are run over (so give another key for other bytes).
/// Whether `steps` read anything of the file, its name or its data.saf entry: what they make then differs by file.
pub(crate) fn reads_context(steps: &[KeyStep]) -> bool {
    let mut any = false;
    each_bytes(steps, &mut |b| {
        any |= matches!(
            b,
            Bytes::File { .. }
                | Bytes::Name { .. }
                | Bytes::EntryName { .. }
                | Bytes::EntryPath { .. }
                | Bytes::EntryOffset { .. }
                | Bytes::EntrySize { .. }
                | Bytes::EntryIndex { .. }
                | Bytes::EntryTime { .. }
                | Bytes::RoleRow { .. }
                | Bytes::Index { .. }
        )
    });
    any
}

pub(crate) fn reads_file(steps: &[KeyStep]) -> bool {
    let mut any = false;
    each_bytes(steps, &mut |b| any |= matches!(b, Bytes::File { .. }));
    any
}

/// The file spans the steps read that a save makes anew: within the layer's header or trailer, not pinned.
pub(crate) fn fresh_spans(steps: &[KeyStep], out: &mut Vec<(Pos, usize)>) {
    for s in steps {
        let salt = match s {
            KeyStep::Hkdf {
                salt: Some(salt), ..
            }
            | KeyStep::Evp {
                salt: Some(salt), ..
            } => salt,
            KeyStep::Pbkdf1 { salt, .. }
            | KeyStep::Pbkdf2 { salt, .. }
            | KeyStep::Scrypt { salt, .. }
            | KeyStep::Bcrypt { salt, .. }
            | KeyStep::BcryptPbkdf { salt, .. }
            | KeyStep::Argon2 { salt, .. } => salt,
            KeyStep::Decrypt { key, iv, .. } => {
                fresh_spans(key, out);
                fresh_spans(iv, out);
                continue;
            }
            KeyStep::Encrypt { key: steps, .. }
            | KeyStep::Repeat { steps, .. }
            | KeyStep::Unwrap { key: steps, .. } => {
                fresh_spans(steps, out);
                continue;
            }
            _ => continue,
        };
        if let Bytes::File {
            pos,
            len,
            pin: false,
        } = salt
        {
            out.push((*pos, *len));
        }
    }
}
