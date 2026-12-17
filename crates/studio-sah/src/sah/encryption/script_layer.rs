//! The seam for a recipe's script layer: [`run`] decodes or encodes one layer's bytes. Every script (Rhai
//! `fn decode(level)` with `output(..)`, or a WebAssembly module, `docs/script-abi.md` of `studio-script`) runs in
//! `studio_script`, the one sandbox, which sees the layer's bytes, the file's name and path, the recipe's params and the role keys
//! (passed only through its `Inputs`, never logged). Scripts run only when the recipe's owner turned them on.
//! The params are not secret (`studio_script` does not redact them); a Rhai script reads its input in chunks
//! of 16 KiB or less, as its per-value caps hold. Its `apply` calls studio-crypt's ciphers by name
//! ([`super::primitives`]).

use std::collections::BTreeMap;
use std::path::Path;

use base64::Engine as _;
use studio_script::{Code, Inputs, Level, Limits, Output, ParamValue, ReadAt};
use zeroize::Zeroizing;

use super::doc::{MAX_FILE, MAX_OUTPUT, ScriptLang, cut};
use super::steps::Run;

/// The most bytes a WebAssembly module (its base64 text decoded) may be.
const MAX_MODULE: usize = MAX_FILE;

fn said(e: &studio_script::ScriptError) -> String {
    let mut why = e.to_string();
    cut(&mut why, 200);
    why
}

/// The module's bytes: a WebAssembly script is kept as base64 text.
fn module(source: &str) -> Result<Vec<u8>, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(source.trim())
        .map_err(|_| "a WebAssembly script is kept as base64")?;
    if bytes.len() > MAX_MODULE {
        return Err(format!(
            "a WebAssembly module is at most {MAX_MODULE} bytes"
        ));
    }
    Ok(bytes)
}

/// Whether the script is acceptable as a recipe holds it, compiling nothing: a script is compiled only when its owner
/// has turned scripts on and it runs ([`run`]). A Rhai script is text naming `decode`; a WebAssembly one a module in
/// base64 within its bound, exporting it.
pub(crate) fn check(source: &str, lang: ScriptLang) -> Result<(), String> {
    match lang {
        ScriptLang::Rhai if !names(source.as_bytes(), "fn decode") => {
            Err("a script defines `fn decode(level)`".into())
        }
        ScriptLang::Rhai => Ok(()),
        ScriptLang::Wasm => match names(&module(source)?, "decode") {
            true => Ok(()),
            false => Err("a WebAssembly script exports `decode`".into()),
        },
    }
}

/// Whether it can write back: it names `encode` (Rhai's `fn encode`, an export of the module), seen without compiling
/// it. One that only seems to is refused when it is run to write.
pub(crate) fn has_encode(source: &str, lang: ScriptLang) -> bool {
    match lang {
        ScriptLang::Rhai => names(source.as_bytes(), "fn encode"),
        ScriptLang::Wasm => module(source).is_ok_and(|b| names(&b, "encode")),
    }
}

/// Whether `text` holds `word`.
fn names(text: &[u8], word: &str) -> bool {
    text.windows(word.len()).any(|w| w == word.as_bytes())
}

/// `data` decoded (or, `decode` false, encoded) by the script. Encoding, `stored` is what this layer held when the
/// file was opened (empty for a new file): the script reads it as its archive, to write back a header, trailer or IV
/// it holds.
pub(crate) fn run(
    source: &str,
    lang: ScriptLang,
    roles: &[String],
    data: &[u8],
    stored: &[u8],
    decode: bool,
    run: &Run,
) -> Result<Zeroizing<Vec<u8>>, String> {
    let (archive, input): (&dyn ReadAt, Option<&dyn ReadAt>) = match decode {
        true => (&data, None),
        false => (&stored, Some(&data)),
    };
    let limits = Limits {
        max_output: MAX_OUTPUT as u64,
        max_buffered: MAX_OUTPUT,
        max_entries: 0,
        rhai_backstop: super::budget::script_time()?,
        ..Limits::default()
    };
    match run_io(
        source,
        lang,
        roles,
        archive,
        input,
        run,
        &limits,
        &at_most(limits.max_output),
        None,
    )? {
        Output::Bytes(b) => Ok(b),
        Output::Streamed(_) | Output::Entries(_) => {
            Err("a data.sah script gives its bytes, not entries".into())
        }
    }
}

/// Fuel for a script over `n` bytes: the default, and 64 a byte more (a WebAssembly xor takes about 24, Rhai's
/// `xor` 3), so a script over a whole data.saf is bounded by its size rather than stopped at the default.
fn fuel_for(n: u64) -> u64 {
    Limits::default().fuel.saturating_add(n.saturating_mul(64))
}

/// The most bytes a script may write over a whole data.saf of `n` bytes: 8 for each of them and 32 MiB more, at most
/// 16 GiB. A layer that is a cipher or a frame writes about as many as it reads, one that unpacks a few times as many
/// (game files pack to a third or so), and no client's data.saf comes near 16 GiB; what it writes goes to a temporary
/// file, whose folder and its free bytes are `disk`: all but the last [`LEFT_FREE`] of those at most. And what to say
/// when a script would write more: which of the two stopped it.
fn output_for(n: u64, disk: Option<(&Path, u64)>) -> (u64, String) {
    const MOST: u64 = 16 << 30;
    let most = n
        .saturating_mul(8)
        .saturating_add(MAX_OUTPUT as u64)
        .min(MOST);
    match disk {
        Some((dir, free)) if free.saturating_sub(LEFT_FREE) < most => (
            free.saturating_sub(LEFT_FREE),
            format!(
                "the disk of {} has {} MiB free, and the last {} are left free",
                dir.display(),
                free >> 20,
                LEFT_FREE >> 20
            ),
        ),
        _ => (most, at_most(most)),
    }
}

/// The free bytes a script's temporary file leaves on its disk, for the system and the programs that share it.
const LEFT_FREE: u64 = 256 << 20;

fn at_most(n: u64) -> String {
    format!("at most {} MiB here", n >> 20)
}

/// The time a script over `n` bytes may take: its share of the open's, and a second for each 16 MiB more.
fn time_for(n: u64) -> Result<std::time::Duration, String> {
    let base = super::budget::script_time()?;
    Ok(base.saturating_add(std::time::Duration::from_secs(n >> 24)))
}

/// A whole data.saf's bytes (`input`, `len` of them) decoded (or, `decode` false, encoded) by the script into `out`,
/// streamed: no more than a read's window of them is held. Encoding, its archive is empty: the data.saf it replaces
/// is not passed (the script writes its header, trailer and IV anew, from its random source when it needs one).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_whole(
    source: &str,
    lang: ScriptLang,
    roles: &[String],
    input: &dyn ReadAt,
    decode: bool,
    run: &Run,
    out: &mut dyn std::io::Write,
) -> Result<u64, String> {
    let empty: &[u8] = &[];
    let (archive, plain): (&dyn ReadAt, Option<&dyn ReadAt>) = match decode {
        true => (input, None),
        false => (&empty, Some(input)),
    };
    // Decoded bytes go to a temporary file. Encoded ones go to the data.saf being written, whose save asks for its room
    // before it starts.
    let temp = std::env::temp_dir();
    let disk = match decode {
        true => Some((
            temp.as_path(),
            fs4::available_space(&temp)
                .map_err(|e| format!("the free space of {} is not known ({e})", temp.display()))?,
        )),
        false => None,
    };
    let (max_output, too_large) = output_for(input.len(), disk);
    let limits = Limits {
        fuel: fuel_for(input.len()),
        max_output,
        max_buffered: MAX_OUTPUT,
        max_entries: 0,
        rhai_backstop: time_for(input.len())?,
        ..Limits::default()
    };
    match run_io(
        source,
        lang,
        roles,
        archive,
        plain,
        run,
        &limits,
        &too_large,
        Some(out),
    )? {
        Output::Streamed(n) => Ok(n),
        Output::Bytes(_) | Output::Entries(_) => {
            Err("a data.saf script gives its bytes, not entries".into())
        }
    }
}

/// One run of the script over `archive` (and, encoding, `input`), its output buffered or streamed to `sink`;
/// `too_large` says what its limit is when it would write more.
#[allow(clippy::too_many_arguments)]
fn run_io(
    source: &str,
    lang: ScriptLang,
    roles: &[String],
    archive: &dyn ReadAt,
    input: Option<&dyn ReadAt>,
    run: &Run,
    limits: &Limits,
    too_large: &str,
    sink: Option<&mut dyn std::io::Write>,
) -> Result<Output, String> {
    if !run.ctx.scripts {
        return Err(
            "its scripts are off: the recipe's owner turns them on for this recipe before they run"
                .into(),
        );
    }
    let wasm;
    let code = match lang {
        ScriptLang::Rhai => Code::Rhai(source),
        ScriptLang::Wasm => {
            wasm = module(source)?;
            Code::Wasm(&wasm)
        }
    };
    // This crate's own tests run in a program that is no script host.
    #[cfg(test)]
    if studio_script::isolation().is_none() {
        studio_script::set_isolation(studio_script::Isolation::InProcess);
    }
    // Only the roles the layer names, in its order: a script could write what it sees into the file it saves.
    let keys: Vec<(String, &[u8])> = roles
        .iter()
        .map(|role| {
            // The script sees it, and may write it: kept as direct ([`super::leak`]).
            run.whole_role(role).map(|bytes| (role.clone(), bytes))
        })
        .collect::<Result<_, _>>()?;
    let params: BTreeMap<String, ParamValue> = run
        .params
        .iter()
        .map(|p| (p.name.clone(), ParamValue::Str(p.value.clone())))
        .collect();
    // An entry's script is told it runs over an entry, and which (`script-abi.md`); data.saf's, over data.saf.
    let entry = run.ctx.entry.map(entry_meta);
    let level = match (&entry, run.ctx.name) {
        (Some(_), _) => Level::Entry,
        (None, "data.saf") => Level::Saf,
        (None, _) => Level::Sah,
    };
    // A data.saf's or an entry's script reads its client's data.sah as the companion.
    let index = run.ctx.index;
    let companion = index.as_ref().map(|i| i as &dyn ReadAt);
    let encode = input.is_some();
    let primitives = Seeded::new(encode)?;
    let inputs = Inputs {
        file_name: run.ctx.name,
        rel_path: run.ctx.path,
        keys: &keys,
        params: &params,
        input,
        companion,
        entry: entry.as_ref(),
        primitives: Some(&primitives),
        ..Inputs::new(archive, level)
    };
    match (encode, sink) {
        (false, sink) => studio_script::decode(code, &inputs, limits, sink),
        (true, None) => studio_script::encode(code, &inputs, limits),
        (true, Some(sink)) => studio_script::encode_to(code, &inputs, limits, sink),
    }
    .map_err(|e| match e {
        studio_script::ScriptError::OutputTooLarge => format!("{e}: {too_large}"),
        e => said(&e),
    })
}

/// What a script is told of its entry: the index's numbers, its name and path, and as extra fields its time
/// (`time`, when known) and its path without the root folder (`relative_path`).
fn entry_meta(e: super::doc::EntryInfo<'_>) -> studio_script::EntryMeta {
    let mut extra = BTreeMap::new();
    if let Some(t) = e.time {
        extra.insert("time".to_string(), ParamValue::Int(t as i64));
    }
    let relative = e.path.get(e.root..).unwrap_or(e.path);
    extra.insert(
        "relative_path".to_string(),
        ParamValue::Str(crate::file_name::decode_ansi(relative)),
    );
    studio_script::EntryMeta {
        name: crate::file_name::decode_ansi(e.name),
        path: crate::file_name::decode_ansi(e.path),
        offset: e.offset,
        size: e.size,
        index: e.index,
        extra,
    }
}

#[cfg(test)]
thread_local! {
    /// A test's fixed seed for [`Seeded`], so what a script writes with random bytes can be compared.
    pub(crate) static SEED: std::cell::Cell<Option<[u8; 32]>> = const { std::cell::Cell::new(None) };
}

/// The host's cipher primitives ([`super::primitives::Crypt`]), and in `encode` a random source: the primitive
/// `random` fills its bytes from a ChaCha20 stream seeded once a run from the system's random source (a new IV, salt
/// or nonce for each save). A decode has none: what it reads may not depend on chance.
struct Seeded {
    seed: Option<Zeroizing<[u8; 32]>>,
    drawn: std::sync::Mutex<u64>,
}

impl Seeded {
    fn new(encode: bool) -> Result<Self, String> {
        let seed = match encode {
            false => None,
            true => {
                let mut s = Zeroizing::new([0u8; 32]);
                #[cfg(test)]
                if let Some(fixed) = SEED.with(|c| c.get()) {
                    *s = fixed;
                    return Ok(Self {
                        seed: Some(s),
                        drawn: Default::default(),
                    });
                }
                super::cipher::fill_random(s.as_mut_slice()).map_err(|e| e.to_string())?;
                Some(s)
            }
        };
        Ok(Self {
            seed,
            drawn: Default::default(),
        })
    }
}

impl studio_script::Primitives for Seeded {
    fn apply(
        &self,
        name: &str,
        key: Option<&[u8]>,
        params: &[ParamValue],
        data: &mut [u8],
    ) -> Result<(), String> {
        if name != "random" {
            return super::primitives::Crypt.apply(name, key, params, data);
        }
        let seed = self
            .seed
            .as_ref()
            .ok_or("random bytes are given to `encode` only")?;
        let mut drawn = self
            .drawn
            .lock()
            .map_err(|_| "its random source was lost")?;
        data.fill(0);
        let chacha = studio_crypt::stream::StreamCipher::ChaCha {
            rounds: studio_crypt::stream::Rounds::R20,
            counter: 0,
        };
        studio_crypt::stream::apply(seed.as_slice(), &[0u8; 12], &chacha, *drawn, data)
            .map_err(|e| e.to_string())?;
        *drawn += data.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole data.saf's script may write what its input allows, and never into the disk's last free bytes; the
    /// refusal says which of the two stopped it.
    #[test]
    fn a_scripts_output_is_limited_by_its_input_and_by_the_free_space() {
        let dir = std::path::Path::new("temp");
        let (most, why) = output_for(1000, Some((dir, 1 << 40)));
        assert_eq!(most, 8000 + MAX_OUTPUT as u64);
        assert_eq!(why, "at most 32 MiB here");
        assert_eq!(output_for(u64::MAX, None).0, 16 << 30);

        let (most, why) = output_for(1 << 30, Some((dir, LEFT_FREE + (5 << 20))));
        assert_eq!(most, 5 << 20);
        assert!(why.contains("the disk of temp has 261 MiB free"), "{why}");
        assert_eq!(output_for(1000, Some((dir, 10))).0, 0);
    }
}
