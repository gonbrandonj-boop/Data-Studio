//! `--test-effects <file.eft | folder | data.sah>`: every `.EFT` there, read by the client's own reader and tried,
//! printed as JSON. Each effect that reads is written back with nothing changed (byte for byte the file), and then
//! six values of its first, middle and last emitter are changed one at a time with the writer the effect page saves
//! with ([`studio_formats::legacy::effect_write::edited`]): each change is saved to a scratch file and read again, holds
//! the value that was set and nothing else new, changes four bytes at most, and set back gives the file byte for
//! byte. An effect no client reads is counted and named, and is no failure of the studio. No file there is written.
//! The exit code is 1 when a trial fails or no effect there reads.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use studio_formats::effect::edit::{Edits, RecordEdit, apply, same};
use studio_formats::legacy::effect::eft;
use studio_formats::legacy::effect_write::edited;

use super::map_check::{Scratch, guarded};
use super::map_cli::MOST_MAP_BYTES;
use super::source::Files;

pub const ARG: &str = "--test-effects";
pub const USAGE: &str = "data-studio.exe --test-effects <file.eft | folder | data.sah>";

/// The values changed in an emitter, by their names as the effect page sends them: each one number of four bytes that
/// the game takes any value of.
const FIELDS: [&str; 6] = [
    "frameInterval",
    "emissionDuration",
    "angularSpeed",
    "unknown44",
    "attractionStrength",
    "spinSpeed",
];
/// The most effects the report names one by one when none of them failed: the counts say the rest.
const MOST_NAMED: usize = 40;

/// What a start with `args` prints, and whether a trial failed; `None` when it is not this one.
pub fn run(args: &[std::ffi::OsString]) -> Option<Result<(String, bool), String>> {
    if args.first()?.to_str()? != ARG {
        return None;
    }
    if args.len() != 2 {
        return Some(Err(format!("usage: {USAGE}")));
    }
    Some(
        report(Path::new(&args[1]), &std::env::temp_dir()).and_then(|(out, failed)| {
            let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
            Ok((text, failed))
        }),
    )
}

/// What one effect's trial found.
enum Tried {
    /// The emitters it has, and the values changed and set back.
    Ok(usize, usize),
    /// The client's reader refuses the file.
    Unread(String),
    Failed(String),
}

/// Every effect at `path` read and tried, with the trials' scratch folder made in `base`.
pub(super) fn report(path: &Path, base: &Path) -> Result<(Value, bool), String> {
    let files = Files::at(path, ".eft")?;
    if files.len() == 0 {
        return Err(format!("{} holds no .eft", path.display()));
    }
    let scratch = Scratch::under(base)?;
    let (mut whole, mut emitters, mut changed) = (0usize, 0usize, 0usize);
    let (mut unread, mut failed) = (Vec::new(), Vec::new());
    let mut named = Vec::new();
    for k in 0..files.len() {
        let (name, bytes) = files.read(k, MOST_MAP_BYTES);
        let tried = match bytes {
            Ok(bytes) => one(&bytes, &scratch),
            Err(why) => Tried::Failed(why),
        };
        match tried {
            Tried::Ok(records, values) => {
                whole += 1;
                emitters += records;
                changed += values;
                if named.len() < MOST_NAMED {
                    named.push(json!({ "file": name, "emitters": records, "changed": values }));
                }
            }
            Tried::Unread(why) => unread.push(json!({ "file": name, "unread": why })),
            Tried::Failed(why) => failed.push(json!({ "file": name, "failed": why })),
        }
    }
    let mut note = format!(
        "Every change was saved to a scratch file and read again; no file there was written.{}",
        files.note()
    );
    if whole > named.len() {
        note.push_str(&format!(
            " The first {} effects that passed are named; the counts are of all.",
            named.len()
        ));
    }
    if let Err(left) = scratch.finish() {
        note = format!("{note} {left}");
    }
    let none = whole == 0;
    if none {
        note.push_str(" No effect there reads.");
    }
    let bad = failed.len();
    let report = json!({
        "effects": files.len(),
        "written back the same": whole,
        "emitters": emitters,
        "values changed and set back": changed,
        "no client reads": unread.len(),
        "failed": bad,
        "note": note,
        "failures": failed,
        "unread": unread,
        "files": named,
    });
    Ok((report, bad > 0 || none))
}

fn words(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The numbers of `field` in emitter `index` of the effect `bytes`, as the effect page is sent them.
fn sent(bytes: &[u8], index: usize, field: &str) -> Result<Value, String> {
    let file = eft(bytes).map_err(words)?;
    let record = file.records.get(index).ok_or("no such emitter")?;
    let Value::Object(mut fields) = serde_json::to_value(record).map_err(words)? else {
        return Err("an emitter that is no list of fields".to_owned());
    };
    fields
        .remove(field)
        .ok_or_else(|| format!("an emitter has no {field}"))
}

fn set(index: usize, field: &str, value: f32) -> Edits {
    Edits {
        records: vec![RecordEdit {
            index,
            values: BTreeMap::from([(field.to_owned(), vec![Some(f64::from(value))])]),
            ..RecordEdit::default()
        }],
        ..Edits::default()
    }
}

/// One effect: written back the same, then [`FIELDS`] of its first, middle and last emitter changed and set back.
/// An effect the program stops on has failed, in those words, and the others still run.
fn one(bytes: &[u8], scratch: &Scratch) -> Tried {
    let tried = || {
        let file = match eft(bytes) {
            Ok(file) => file,
            Err(e) => return Tried::Unread(e.to_string()),
        };
        match changes(bytes, file.records.len(), scratch) {
            Ok(values) => Tried::Ok(file.records.len(), values),
            Err(why) => Tried::Failed(why),
        }
    };
    guarded(tried).unwrap_or_else(Tried::Failed)
}

fn changes(bytes: &[u8], records: usize, scratch: &Scratch) -> Result<usize, String> {
    let unchanged = edited(bytes, &Edits::default()).map_err(words)?;
    if scratch.saved(&unchanged)? != bytes {
        return Err("written back with nothing changed, it is not the file".to_owned());
    }
    let was = eft(bytes).map_err(words)?;
    let last = records.saturating_sub(1);
    let mut some = vec![0, last / 2, last];
    some.dedup();
    let mut done = 0;
    for index in some.into_iter().filter(|i| *i < records) {
        for field in FIELDS {
            let at = |why: String| format!("emitter {}, {field}: {why}", index + 1);
            // A value the file holds as no number is sent as none: any number is another value than it.
            let old = sent(bytes, index, field)
                .map_err(at)?
                .as_f64()
                .map(|v| v as f32);
            let new = old
                .map(|v| v + 1.5)
                .filter(|v| v.is_finite() && Some(*v) != old)
                .unwrap_or(1234.5);
            let edit = set(index, field, new);
            let made = edited(bytes, &edit).map_err(|e| at(words(e)))?;
            let saved = scratch.saved(&made).map_err(at)?;
            let read =
                eft(&saved).map_err(|e| at(format!("saved, it does not open again: {e}")))?;
            let want = apply(&was, &edit).map_err(|e| at(words(e)))?;
            if !same(&read, &want)
                || sent(&saved, index, field).map_err(at)?.as_f64() != Some(f64::from(new))
            {
                return Err(at(
                    "saved and opened again, it does not hold the value that was set".to_owned(),
                ));
            }
            let other: Vec<usize> = (0..bytes.len().min(saved.len()))
                .filter(|&i| bytes[i] != saved[i])
                .collect();
            let apart = other.last().zip(other.first()).map_or(0, |(l, f)| l - f);
            if saved.len() != bytes.len() || other.is_empty() || apart >= 4 {
                return Err(at("other bytes than the value's four changed".to_owned()));
            }
            // Set back: what the page's Undo and a save leave. A value that was no number is put back by its bits,
            // which only the file has, so there the file itself is what is compared.
            let back = match old {
                Some(old) => edited(&saved, &set(index, field, old)).map_err(|e| at(words(e)))?,
                None => bytes.to_vec(),
            };
            if scratch.saved(&back).map_err(at)? != bytes {
                return Err(at("set back, the effect is not the file".to_owned()));
            }
            // Made again from the file, it is the effect as it was saved.
            if edited(bytes, &edit).map_err(|e| at(words(e)))? != saved {
                return Err(at(
                    "made again, the effect is not as it was saved".to_owned()
                ));
            }
            done += 1;
        }
    }
    Ok(done)
}

/// The report's lists by their names, for the tests.
#[cfg(test)]
#[allow(clippy::expect_used)]
fn list<'a>(v: &'a Value, name: &str) -> &'a Vec<Value> {
    v[name].as_array().expect("a list")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// An EFT with `emitters` emitters whose every number is 0, and one sequence that starts the first.
    fn effect(emitters: u32) -> Vec<u8> {
        let name = |name: &[u8]| [&(name.len() as u32).to_le_bytes()[..], name].concat();
        let one = 1u32.to_le_bytes();
        let mut out = [
            b"EFT".to_vec(),
            0u32.to_le_bytes().to_vec(),
            one.to_vec(),
            name(b"fog.dds\0"),
            emitters.to_le_bytes().to_vec(),
        ]
        .concat();
        for _ in 0..emitters {
            out.extend(name(b"spark\0"));
            // 44 values, three empty lists of keys, four values and an empty list of textures.
            out.extend(vec![0; 4 * 52]);
        }
        out.extend([one.to_vec(), name(b"cast\0"), one.to_vec(), vec![0; 8]].concat());
        out
    }

    fn start(args: &[&str]) -> Option<Result<(String, bool), String>> {
        run(&args.iter().map(Into::into).collect::<Vec<_>>())
    }

    #[test]
    fn a_folders_effects_are_changed_and_set_back_and_one_no_client_reads_is_named() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Effect")).unwrap();
        let (a, b) = (
            dir.path().join("Effect").join("a.EFT"),
            dir.path().join("Effect").join("b.eft"),
        );
        std::fs::write(&a, effect(1)).unwrap();
        std::fs::write(&b, effect(5)).unwrap();
        std::fs::write(dir.path().join("Effect").join("c.eft"), b"EFT").unwrap();
        std::fs::write(dir.path().join("Effect").join("d.dds"), b"no effect").unwrap();
        let (text, failed) = start(&[ARG, dir.path().to_str().unwrap()])
            .unwrap()
            .unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(!failed, "{text}");
        assert_eq!(v["effects"], 3);
        assert_eq!(v["written back the same"], 2);
        assert_eq!(v["emitters"], 6);
        // One emitter: six values. Five: the first, the third and the last, six each.
        assert_eq!(v["values changed and set back"], 6 + 18);
        assert_eq!(
            (&v["no client reads"], &v["failed"]),
            (&json!(1), &json!(0))
        );
        assert!(
            list(&v, "unread")[0]["file"]
                .as_str()
                .unwrap()
                .ends_with("c.eft")
        );
        assert_eq!(list(&v, "files").len(), 2);
        assert_eq!(std::fs::read(&a).unwrap(), effect(1));
        assert_eq!(std::fs::read(&b).unwrap(), effect(5));
    }

    #[test]
    fn a_value_that_is_no_number_is_changed_and_the_file_is_what_it_is_set_back_to() {
        // The first emitter's frame interval, the ninth number after its name's 3 values and 7 whole numbers.
        let mut bytes = effect(1);
        let at = bytes.windows(6).position(|w| w == b"spark\0").unwrap() + 6 + 4 * 10;
        bytes[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(sent(&bytes, 0, "frameInterval").unwrap(), Value::Null);
        let base = tempfile::tempdir().unwrap();
        let scratch = Scratch::under(base.path()).unwrap();
        assert!(matches!(one(&bytes, &scratch), Tried::Ok(1, 6)));
        scratch.finish().unwrap();
    }

    #[test]
    fn no_effect_that_reads_fails_the_start_and_wrong_arguments_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.eft");
        std::fs::write(&path, b"EFT").unwrap();
        let (text, failed) = start(&[ARG, path.to_str().unwrap()]).unwrap().unwrap();
        assert!(failed && text.contains("No effect there reads"), "{text}");
        // A file that is not there is a place that cannot be read: wrong arguments, not a failed effect.
        let why = start(&[ARG, dir.path().join("none.eft").to_str().unwrap()])
            .unwrap()
            .unwrap_err();
        assert!(why.contains("none.eft cannot be read"), "{why}");
        assert!(start(&[ARG]).unwrap().is_err());
        assert!(start(&["--test-svmap", "a"]).is_none());
        let why = start(&[ARG, dir.path().join("none").to_str().unwrap()])
            .unwrap()
            .unwrap_err();
        assert!(!why.is_empty());
        let empty = tempfile::tempdir().unwrap();
        let why = start(&[ARG, empty.path().to_str().unwrap()])
            .unwrap()
            .unwrap_err();
        assert!(why.contains("holds no .eft"), "{why}");
    }
}
