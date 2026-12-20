//! `--test-all <data.sah | data.spk | folder> [ep6 | ep8]`: every kind of file the headless trials know, in one run
//! and one report. The maps there with every trial a map has (map_check.rs, map_trials.rs), the effects
//! (effect_check.rs) and the server maps (svmap_check.rs). A kind the place holds none of is said so and is no
//! failure; a place that holds none of the three is refused. One file is tried by its own kind alone. The exit code is
//! 1 when any kind's report says so.

use std::path::Path;

use serde_json::{Value, json};

use super::{effect_check, map_check, svmap_check};

pub const ARG: &str = "--test-all";
pub const USAGE: &str = "data-studio.exe --test-all <data.sah | data.spk | folder | file.wld | file.eft | file.svmap> \
                         [ep6 | ep8]";

const NONE: &str = "none there";

/// What a start with `args` prints, and whether a kind's report failed; `None` when it is not this one.
pub fn run(args: &[std::ffi::OsString]) -> Option<Result<(String, bool), String>> {
    if args.first()?.to_str()? != ARG {
        return None;
    }
    let episode8 = match args.get(2).and_then(|a| a.to_str()) {
        None if args.len() == 2 => None,
        Some("ep6") if args.len() == 3 => Some(false),
        Some("ep8") if args.len() == 3 => Some(true),
        _ => return Some(Err(format!("usage: {USAGE}"))),
    };
    Some(
        report(Path::new(&args[1]), episode8, &std::env::temp_dir()).and_then(|(out, failed)| {
            let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
            Ok((text, failed))
        }),
    )
}

/// One kind's report: `None` when the place holds no file of it (the report's own words for that), which only a
/// place that is no single file can say.
fn kind(ran: Result<(Value, bool), String>, none: &str) -> Result<Option<(Value, bool)>, String> {
    match ran {
        Ok(done) => Ok(Some(done)),
        Err(why) if why.ends_with(none) => Ok(None),
        Err(why) => Err(why),
    }
}

pub(super) fn report(
    path: &Path,
    episode8: Option<bool>,
    base: &Path,
) -> Result<(Value, bool), String> {
    // A single file is of one kind, by its name.
    let name = path.to_string_lossy().to_ascii_lowercase();
    let single = match path.is_dir() {
        true => None,
        false => [".wld", ".eft", ".svmap"]
            .into_iter()
            .find(|ext| name.ends_with(ext)),
    };
    let wanted = |ext: &str| single.is_none_or(|only| only == ext);
    let maps = match wanted(".wld") {
        true => kind(
            map_check::report(path, episode8, base, map_check::EVERY),
            "holds no .wld",
        )?,
        false => None,
    };
    let effects = match wanted(".eft") {
        true => kind(effect_check::report(path, base), "holds no .eft")?,
        false => None,
    };
    let server = match wanted(".svmap") {
        true => kind(svmap_check::report(path, base), "holds no .svmap")?,
        false => None,
    };
    if maps.is_none() && effects.is_none() && server.is_none() {
        return Err(format!(
            "{} holds no .wld, no .eft and no .svmap",
            path.display()
        ));
    }
    let failed = [&maps, &effects, &server]
        .iter()
        .any(|k| k.as_ref().is_some_and(|(_, failed)| *failed));
    let part = |k: Option<(Value, bool)>| k.map_or(json!(NONE), |(report, _)| report);
    let out = json!({
        "failed": failed,
        "maps": part(maps),
        "effects": part(effects),
        "server maps": part(server),
    });
    Ok((out, failed))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::legacy::map_edit_tests::field;

    fn start(args: &[&str]) -> Option<Result<(String, bool), String>> {
        run(&args.iter().map(Into::into).collect::<Vec<_>>())
    }

    #[test]
    fn every_kind_there_is_tried_and_a_kind_that_is_not_there_is_said() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("world")).unwrap();
        std::fs::write(dir.path().join("world").join("0.wld"), field(false)).unwrap();
        let at = dir.path().to_str().unwrap();
        let (text, failed) = start(&[ARG, at, "ep6"]).unwrap().unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(!failed && v["failed"] == false, "{text}");
        assert_eq!(v["maps"]["maps"], 1);
        // Every trial of a map ran.
        let trials = v["maps"]["files"][0]["trials"].as_object().unwrap();
        assert_eq!(trials.len(), map_check::EVERY.len(), "{text}");
        assert_eq!(
            (&v["effects"], &v["server maps"]),
            (&json!(NONE), &json!(NONE))
        );

        // An effect no client reads and a server map cut short: each kind's own report, and the start fails.
        std::fs::write(dir.path().join("a.eft"), b"EFT").unwrap();
        std::fs::write(dir.path().join("1.svmap"), b"cut").unwrap();
        let (text, failed) = start(&[ARG, at, "ep6"]).unwrap().unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(failed && v["failed"] == true, "{text}");
        assert_eq!(v["effects"]["no client reads"], 1);
        assert_eq!(v["server maps"]["refused"], 1);
        assert_eq!(v["maps"]["failed"], 0);

        // One file is tried by its own kind alone.
        let map = dir.path().join("world").join("0.wld");
        let (text, failed) = start(&[ARG, map.to_str().unwrap(), "ep6"])
            .unwrap()
            .unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(!failed, "{text}");
        assert_eq!(
            (&v["maps"]["maps"], &v["effects"]),
            (&json!(1), &json!(NONE))
        );
    }

    #[test]
    fn a_place_with_none_of_the_kinds_and_wrong_arguments_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"x").unwrap();
        let why = start(&[ARG, dir.path().to_str().unwrap()])
            .unwrap()
            .unwrap_err();
        assert!(
            why.ends_with("holds no .wld, no .eft and no .svmap"),
            "{why}"
        );
        assert!(start(&[ARG]).unwrap().is_err());
        assert!(start(&[ARG, "a", "ep7"]).unwrap().is_err());
        assert!(start(&["--map-check", "a"]).is_none());
        // A place that cannot be opened is refused in the opener's words, not passed over as holding nothing.
        let why = start(&[ARG, dir.path().join("gone.sah").to_str().unwrap()])
            .unwrap()
            .unwrap_err();
        assert!(!why.contains("holds no"), "{why}");
    }
}
