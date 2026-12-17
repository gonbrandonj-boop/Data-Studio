//! Key material for the search: each way a key file reads ([`Reading`]), and each derivation of `space.json` from a
//! reading ([`Unit`]), its bytes computed once ([`derive`]) and stated as the recipe's key steps ([`steps`]).

use std::sync::atomic::AtomicBool;

use studio_crypt::hash::HashId;
use studio_crypt::kdf::{self, Limits};
use studio_crypt::keytext::{self, KeyForm};
use zeroize::Zeroizing;

use super::super::recipe::Pos;
use super::super::steps::{Bytes, KeyStep};
use super::hints::Hints;
use super::space::{KeyStepSpec, SaltKind, Space, StepKind};

/// The most bytes a reading may hold (a secret a key is derived from).
const MAX_READING: usize = 4096;
/// The role every found recipe binds its key file to.
pub const ROLE: &str = "key";

/// One way key file `file` reads: its bytes (`secret`), with its last bytes an IV (`tail`) when `split`.
pub struct Reading {
    pub file: usize,
    pub form: KeyForm,
    pub secret: Zeroizing<Vec<u8>>,
    pub tail: Option<Zeroizing<Vec<u8>>>,
    /// The file's likeliest reading (the first of the space's forms that reads it), searched before the others.
    pub primary: bool,
}

/// Every reading of each key file the space names, each once; the likeliest of each file first.
pub(super) fn readings(space: &Space, files: &[Zeroizing<Vec<u8>>]) -> Vec<Reading> {
    let mut out: Vec<Reading> = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let mut seen: Vec<Zeroizing<Vec<u8>>> = Vec::new();
        for form in &space.readings {
            let Ok(bytes) = keytext::read(form, file, MAX_READING) else {
                continue;
            };
            if seen.contains(&bytes) {
                continue;
            }
            let primary = seen.is_empty();
            let n = space.key_iv_tail;
            if n > 0 && bytes.len() > n {
                out.push(Reading {
                    file: i,
                    form: form.clone(),
                    secret: Zeroizing::new(bytes[..bytes.len() - n].to_vec()),
                    tail: Some(Zeroizing::new(bytes[bytes.len() - n..].to_vec())),
                    primary,
                });
            }
            out.push(Reading {
                file: i,
                form: form.clone(),
                secret: bytes.clone(),
                tail: None,
                primary,
            });
            seen.push(bytes);
        }
    }
    out
}

/// One derivation to try: of reading `reading`, by key step `step` of the space, with these rounds and salt span, and
/// a hinted client label ([`Hints::labels`], by index) used as `LabelUse` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Unit {
    pub reading: usize,
    pub step: usize,
    pub rounds: u32,
    pub salt: Option<(usize, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<(u8, LabelUse)>,
    /// The derivation's output length when its bytes depend on it (Argon2's): the key, or the key and an IV after it,
    /// exactly. 0: [`Space::derive_len`] bytes, any prefix of which is the shorter output.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub out: u16,
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

/// The output lengths a derivation whose bytes depend on its length is made at: each key length of the space (twice a
/// block cipher's for SIV), and each with an IV after it.
fn exact_outs(space: &Space) -> Vec<u16> {
    let siv = space.modes.iter().any(|m| m.id == "siv");
    let mut keys: Vec<usize> = Vec::new();
    for c in &space.ciphers {
        for &k in &c.keys {
            keys.push(k);
            if siv && c.block.is_some() {
                keys.push(2 * k);
            }
        }
    }
    let mut ivs: Vec<usize> = space
        .modes
        .iter()
        .flat_map(|m| m.nonces.iter().copied())
        .collect();
    // Block IVs and stream ciphers' nonces.
    ivs.extend([8, 12, 16, 24]);
    let mut out: Vec<u16> = Vec::new();
    for &k in &keys {
        let with_iv: &[usize] = if space
            .nonce_sources
            .contains(&super::space::NonceSource::KdfTail)
        {
            &ivs
        } else {
            &[]
        };
        for n in std::iter::once(k).chain(with_iv.iter().map(|&iv| k + iv)) {
            if let Ok(n) = u16::try_from(n)
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
    }
    out.sort_unstable();
    out
}

/// How a unit uses a hinted client label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LabelUse {
    /// HKDF's info.
    Info,
    /// The salt, in place of one in the file.
    Salt,
}

/// The most hinted labels, and hinted round counts, tried.
const MAX_LABELS: usize = 8;
const MAX_ROUNDS: usize = 8;

impl Unit {
    /// Whether a hint chose this unit's label or rounds.
    pub fn hinted(&self, space: &Space, hints: &Hints) -> bool {
        self.label.is_some()
            || space.key_steps.get(self.step).is_some_and(|s| {
                s.kind == StepKind::Pbkdf2
                    && !s.rounds.contains(&self.rounds)
                    && hints.rounds.iter().any(|w| w.value == self.rounds)
            })
    }
}

/// The hinted label `unit` uses as `want`.
fn label<'a>(hints: &'a Hints, unit: &Unit, want: LabelUse) -> Option<&'a [u8]> {
    let (i, used) = unit.label?;
    (used == want).then(|| hints.labels.get(usize::from(i)).map(|w| &w.value.bytes[..]))?
}

/// Every unit for `readings` of `file`, in the order they are tried: by tier, the likeliest readings first, then the
/// cheaper derivations. Hinted labels and round counts add units.
pub(super) fn units(
    space: &Space,
    readings: &[Reading],
    file: &[u8],
    hints: &Hints,
) -> Vec<(u8, Unit)> {
    let mut out: Vec<(u8, bool, u64, Unit)> = Vec::new();
    let labels = hints.labels.len().min(MAX_LABELS) as u8;
    for (r, reading) in readings.iter().enumerate() {
        for (s, spec) in space.key_steps.iter().enumerate() {
            let mut rounds: Vec<u32> = match spec.rounds.is_empty() {
                true => vec![0],
                false => spec.rounds.clone(),
            };
            if spec.kind == StepKind::Pbkdf2 {
                for w in hints.rounds.iter().take(MAX_ROUNDS) {
                    if w.value > 0 && !rounds.contains(&w.value) {
                        rounds.push(w.value);
                    }
                }
            }
            let salts: Vec<Option<(usize, usize)>> = match spec.salt {
                SaltKind::None => vec![None],
                kind => space.spans_for(kind, file).into_iter().map(Some).collect(),
            };
            let outs = match spec.kind {
                StepKind::Argon2id => exact_outs(space),
                _ => vec![0],
            };
            let mut push = |n: u32, salt, label| {
                for &o in &outs {
                    let unit = Unit {
                        reading: r,
                        step: s,
                        rounds: n,
                        salt,
                        label,
                        out: o,
                    };
                    out.push((spec.tier, !reading.primary, cost(spec, n), unit));
                }
            };
            for &n in &rounds {
                for &salt in &salts {
                    push(n, salt, None);
                    if spec.kind == StepKind::Hkdf {
                        (0..labels).for_each(|i| push(n, salt, Some((i, LabelUse::Info))));
                    }
                }
                if spec.kind != StepKind::Asis && spec.kind != StepKind::Digest {
                    (0..labels).for_each(|i| push(n, None, Some((i, LabelUse::Salt))));
                }
            }
        }
    }
    out.sort_by_key(|(tier, secondary, cost, _)| (*tier, *secondary, *cost));
    out.into_iter().map(|(t, _, _, u)| (t, u)).collect()
}

fn cost(spec: &KeyStepSpec, rounds: u32) -> u64 {
    cost_us(spec, rounds)
}

/// About how long (microseconds) a derivation by `spec` with `rounds` takes, for the order work is done in.
pub(super) fn cost_us(spec: &KeyStepSpec, rounds: u32) -> u64 {
    match spec.kind {
        StepKind::Asis | StepKind::Digest | StepKind::Hkdf | StepKind::Evp => 2,
        // An 80-byte output is several PRF blocks, each two hash compressions a round.
        StepKind::Pbkdf2 => 2 * u64::from(rounds).max(1),
        StepKind::Scrypt | StepKind::Argon2id => 30_000,
    }
}

/// The bytes `unit` derives from its reading for `file` (its key, then what follows it); `None` when it cannot (a
/// salt outside the file, a reading too long for the step, a cancelled or over-costly derivation).
pub(super) fn derive(
    space: &Space,
    readings: &[Reading],
    unit: &Unit,
    file: &[u8],
    hints: &Hints,
    cancel: &AtomicBool,
) -> Option<Zeroizing<Vec<u8>>> {
    let spec = space.key_steps.get(unit.step)?;
    let reading = readings.get(unit.reading)?;
    let pass = &reading.secret[..];
    let salt = match unit.salt {
        Some((at, len)) => Some(file.get(at..at.checked_add(len)?)?),
        None => label(hints, unit, LabelUse::Salt),
    };
    let info = label(hints, unit, LabelUse::Info).unwrap_or_default();
    let len = match unit.out {
        0 => space.derive_len,
        n => usize::from(n),
    };
    let limits = Limits::DEFAULT.with_cancel(cancel);
    let hash = spec.hash.unwrap_or(HashId::Sha256);
    Some(match spec.kind {
        StepKind::Asis => Zeroizing::new(pass.to_vec()),
        StepKind::Digest => Zeroizing::new(studio_crypt::hash::digest(hash, &[pass])),
        StepKind::Hkdf => kdf::hkdf(hash, pass, salt, info, len).ok()?,
        StepKind::Pbkdf2 => kdf::pbkdf2(hash, pass, salt?, unit.rounds, len, &limits).ok()?,
        StepKind::Evp => evp(hash, pass, salt, len),
        StepKind::Scrypt => {
            kdf::scrypt(pass, salt?, spec.n?, spec.r?, spec.p?, len, &limits).ok()?
        }
        StepKind::Argon2id => {
            kdf::argon2(&argon2_params(spec)?, pass, salt?, None, None, len, &limits).ok()?
        }
    })
}

fn argon2_params(spec: &KeyStepSpec) -> Option<kdf::Argon2Params> {
    Some(kdf::Argon2Params {
        variant: kdf::Argon2Type::Argon2id,
        version: kdf::Argon2Version::V0x13,
        memory_kib: spec.memory_kib?,
        iterations: spec.iterations?,
        parallelism: spec.parallelism?,
    })
}

/// OpenSSL's `EVP_BytesToKey`, one round, a salt of any length: digests chained until `len` bytes.
fn evp(hash: HashId, pass: &[u8], salt: Option<&[u8]>, len: usize) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(Vec::with_capacity(len + 64));
    let mut last = Zeroizing::new(Vec::new());
    while out.len() < len {
        last = Zeroizing::new(studio_crypt::hash::digest(
            hash,
            &[&last, pass, salt.unwrap_or_default()],
        ));
        if last.is_empty() {
            break;
        }
        out.extend_from_slice(&last);
    }
    out.truncate(len);
    out
}

/// The recipe's key steps for `unit`: the role's bytes (less an IV tail), then the derivation, taken from byte `at` for
/// `len` bytes (the key: from 0; an IV after the key: from the key's length).
pub(super) fn steps(
    space: &Space,
    readings: &[Reading],
    unit: &Unit,
    hints: &Hints,
    at: usize,
    len: usize,
) -> Option<Vec<KeyStep>> {
    let spec = space.key_steps.get(unit.step)?;
    let reading = readings.get(unit.reading)?;
    let mut out = vec![KeyStep::Bytes {
        bytes: Bytes::Role { role: ROLE.into() },
    }];
    if reading.tail.is_some() {
        out.push(KeyStep::Take {
            from: 0,
            to: reading.secret.len(),
        });
    }
    let constant = |b: &[u8]| Bytes::Hex {
        hex: hex::encode(b),
    };
    let salt = match unit.salt {
        Some((at, len)) => Some(Bytes::File {
            pos: Pos::start(at),
            len,
            pin: false,
        }),
        None => label(hints, unit, LabelUse::Salt).map(constant),
    };
    let info = label(hints, unit, LabelUse::Info).map(constant);
    let hash = spec.hash.unwrap_or(HashId::Sha256);
    let end = at.checked_add(len)?;
    match spec.kind {
        StepKind::Asis => {}
        StepKind::Digest => out.push(KeyStep::Hash {
            hash,
            before: None,
            after: None,
        }),
        StepKind::Hkdf => out.push(KeyStep::Hkdf {
            hash,
            salt,
            info,
            len: end,
        }),
        StepKind::Pbkdf2 => out.push(KeyStep::Pbkdf2 {
            prf: hash,
            salt: salt?,
            rounds: unit.rounds,
            len: end,
        }),
        StepKind::Evp => out.push(KeyStep::Evp {
            hash,
            salt,
            count: 1,
            len: end,
        }),
        StepKind::Scrypt => out.push(KeyStep::Scrypt {
            salt: salt?,
            n: spec.n?,
            r: spec.r?,
            p: spec.p?,
            len: end,
        }),
        StepKind::Argon2id => out.push(KeyStep::Argon2 {
            params: argon2_params(spec)?,
            salt: salt?,
            secret: None,
            ad: None,
            len: match unit.out {
                0 => end,
                n => usize::from(n),
            },
        }),
    }
    out.push(KeyStep::Slice { at, len });
    Some(out)
}

/// The IV steps of a key file whose last bytes are its IV: the role's bytes, the tail's first `len`.
pub(super) fn tail_steps(readings: &[Reading], unit: &Unit, len: usize) -> Option<Vec<KeyStep>> {
    let reading = readings.get(unit.reading)?;
    let tail = reading.tail.as_ref()?;
    (len <= tail.len()).then(|| {
        vec![
            KeyStep::Bytes {
                bytes: Bytes::Role { role: ROLE.into() },
            },
            KeyStep::Slice {
                at: reading.secret.len(),
                len,
            },
        ]
    })
}

/// In words, quoting nothing of the key: `hex key file, its last 16 bytes an IV; PBKDF2-SHA256, 4096 rounds, salt at 20
/// (16 bytes)`.
pub(super) fn words(space: &Space, readings: &[Reading], unit: &Unit) -> String {
    let Some((spec, reading)) = space
        .key_steps
        .get(unit.step)
        .zip(readings.get(unit.reading))
    else {
        return String::new();
    };
    let form = serde_json::to_value(&reading.form)
        .ok()
        .and_then(|v| v.get("kind").and_then(|k| k.as_str()).map(str::to_owned))
        .unwrap_or_default();
    let tail = match reading.tail {
        Some(_) => format!(", its last {} bytes an IV", space.key_iv_tail),
        None => String::new(),
    };
    let hash = spec
        .hash
        .and_then(|h| serde_json::to_value(h).ok())
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    let step = match spec.kind {
        StepKind::Asis => "as is".to_owned(),
        StepKind::Digest => format!("{hash} digest"),
        StepKind::Hkdf => format!("HKDF-{hash}"),
        StepKind::Pbkdf2 => format!("PBKDF2-{hash}, {} rounds", unit.rounds),
        StepKind::Evp => format!("EVP_BytesToKey-{hash}"),
        StepKind::Scrypt => "scrypt".to_owned(),
        StepKind::Argon2id => "Argon2id".to_owned(),
    };
    let salt = match (unit.salt, unit.label) {
        (Some((at, len)), _) => format!(", salt at {at} ({len} bytes)"),
        (None, Some((i, LabelUse::Salt))) => format!(", salt the client's label {}", i + 1),
        _ => String::new(),
    };
    let info = match unit.label {
        Some((i, LabelUse::Info)) => format!(", info the client's label {}", i + 1),
        _ => String::new(),
    };
    format!("{form} key file{tail}; {step}{salt}{info}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_hex_key_file_reads_as_hex_first_and_splits_off_an_iv() {
        let space = Space::built_in();
        let file = Zeroizing::new(b"00112233445566778899aabbccddeeff0011223344556677\n".to_vec());
        let r = readings(&space, &[file]);
        assert_eq!(r[0].form, KeyForm::Hex);
        assert!(r[0].primary && r[0].tail.is_some());
        assert_eq!(r[0].secret.len(), 8);
        assert_eq!(r[1].secret.len(), 24);
        assert!(r.iter().any(|x| x.form == KeyForm::Text && !x.primary));
    }

    #[test]
    fn units_come_cheap_and_likely_first_and_derive_as_their_steps_say() {
        let space = Space::built_in();
        let file = vec![7u8; 600];
        let key = Zeroizing::new(b"0123456789abcdef0123456789abcdef".to_vec());
        let r = readings(&space, &[key]);
        let u = units(&space, &r, &file, &Hints::default());
        assert_eq!(u[0].0, 0);
        assert!(u.windows(2).all(|w| w[0].0 <= w[1].0));
        let cancel = AtomicBool::new(false);
        let digest = u
            .iter()
            .find(|(_, x)| space.key_steps[x.step].kind == StepKind::Digest)
            .unwrap()
            .1;
        let d = derive(&space, &r, &digest, &file, &Hints::default(), &cancel).unwrap();
        assert!(d.len() >= 16);
        let s = steps(&space, &r, &digest, &Hints::default(), 0, 16).unwrap();
        assert!(matches!(s.last(), Some(KeyStep::Slice { at: 0, len: 16 })));
        assert!(!words(&space, &r, &digest).contains("0123"));
    }

    #[test]
    fn evp_of_an_eight_byte_salt_is_openssls() {
        let ours = evp(HashId::Md5, b"pw", Some(b"saltsalt"), 48);
        let (k, iv) = kdf::evp_bytes_to_key(
            HashId::Md5,
            b"pw",
            Some(*b"saltsalt"),
            1,
            32,
            16,
            &Limits::DEFAULT,
        )
        .unwrap();
        assert_eq!(&ours[..32], &k[..]);
        assert_eq!(&ours[32..], &iv[..]);
    }
}
