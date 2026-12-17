//! The association through a fake reg.exe only; the real registry is never read or written.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::HashMap;

use super::*;

const EXE: &str = r"C:\Program Files\Data Studio\data-studio.exe";
const OPEN: &str = r#""C:\Program Files\Data Studio\data-studio.exe" "%1""#;
/// This edition's ProgIDs.
const SAH: &str = KINDS[0].prog_id;
const PATCH: &str = KINDS[1].prog_id;

/// A fake `reg.exe`: what it was asked, in order. A query finds what `found` holds for its arguments (joined with
/// `|`), printed as reg.exe prints a value, and nothing else; `add` and `delete` succeed, but call `fail` (counted
/// from 0) fails. The real registry is never read or written.
#[derive(Default)]
struct FakeReg {
    found: HashMap<String, String>,
    fail: Option<usize>,
    calls: RefCell<Vec<Vec<String>>>,
}

impl FakeReg {
    /// The query `args` finds a REG_SZ value `value` (an empty `value`: found, printed with no value line, as an
    /// empty key is). The key's name is printed as reg.exe prints it, its root written out.
    fn with(mut self, args: &[&str], value: &str) -> Self {
        let name = args[1]
            .replacen("HKCU\\", "HKEY_CURRENT_USER\\", 1)
            .replacen("HKCR\\", "HKEY_CLASSES_ROOT\\", 1);
        let out = if value.is_empty() {
            format!("\r\n{name}\r\n\r\n")
        } else {
            format!("\r\n{name}\r\n    (Default)    REG_SZ    {value}\r\n\r\n")
        };
        self.found.insert(args.join("|"), out);
        self
    }

    fn run(&self) -> impl Fn(&[String]) -> CommandResult<Answer> + '_ {
        |args| {
            let n = self.calls.borrow().len();
            self.calls.borrow_mut().push(args.to_vec());
            if self.fail == Some(n) {
                return Ok(Answer {
                    ok: false,
                    err: "ERROR: Access is denied.\r\n".into(),
                    ..Answer::default()
                });
            }
            if args[0] != "query" {
                return Ok(Answer {
                    ok: true,
                    out: "The operation completed successfully.\r\n".into(),
                    ..Answer::default()
                });
            }
            Ok(match self.found.get(&args.join("|")) {
                Some(out) => Answer {
                    ok: true,
                    out: out.clone(),
                    ..Answer::default()
                },
                None => Answer {
                    ok: false,
                    err: "ERROR: The system was unable to find the specified registry key or value.\r\n"
                        .into(),
                    ..Answer::default()
                },
            })
        }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.borrow().clone()
    }

    /// The calls that change something.
    fn changes(&self) -> Vec<Vec<String>> {
        self.calls()
            .into_iter()
            .filter(|c| c[0] != "query")
            .collect()
    }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn choice(ext: &str) -> String {
    format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{ext}\UserChoice")
}

fn command_key(prog_id: &str) -> String {
    format!(r"HKCU\Software\Classes\{prog_id}\shell\open\command")
}

/// The arguments of a first On, with nothing of anyone's there, for one kind.
fn on_args(ext: &str, prog_id: &str, name: &str) -> Vec<Vec<String>> {
    vec![
        args(&["query", &format!("{}Latest", choice(ext)), "/v", "ProgId"]),
        args(&["query", &choice(ext), "/v", "ProgId"]),
        args(&["query", &format!(r"HKCR\{ext}"), "/ve"]),
        args(&[
            "add",
            &format!(r"HKCU\Software\Classes\{prog_id}"),
            "/ve",
            "/d",
            name,
            "/f",
        ]),
        args(&[
            "add",
            &format!(r"HKCU\Software\Classes\{prog_id}\shell\open\command"),
            "/ve",
            "/d",
            OPEN,
            "/f",
        ]),
        args(&[
            "add",
            &format!(r"HKCU\Software\Classes\{ext}\OpenWithProgids"),
            "/v",
            prog_id,
            "/t",
            "REG_NONE",
            "/f",
        ]),
        args(&[
            "add",
            &format!(r"HKCU\Software\Classes\{ext}"),
            "/ve",
            "/d",
            prog_id,
            "/f",
        ]),
    ]
}

fn settings() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn on_writes_exactly_these_arguments() {
    let reg = FakeReg::default();
    let words = turn_on(&reg.run(), Path::new(EXE)).unwrap();
    let mut want = on_args(".sah", SAH, "Shaiya client archive");
    want.extend(on_args(".patch", PATCH, "Shaiya patch"));
    assert_eq!(reg.calls(), want);
    assert_eq!(
        words,
        [
            ".sah files open in the studio on a double click.",
            ".patch files open in the studio on a double click.",
        ]
    );
}

#[test]
fn the_open_command_quotes_the_path_and_the_file() {
    // A path without spaces is quoted as well: the command is the same shape for every folder.
    let reg = FakeReg::default();
    turn_on(&reg.run(), Path::new(r"D:\Tools\data-studio.exe")).unwrap();
    let open: Vec<_> = reg
        .changes()
        .into_iter()
        .filter(|c| c[1].ends_with(r"\shell\open\command"))
        .map(|c| c[4].clone())
        .collect();
    assert_eq!(
        open, [r#""D:\Tools\data-studio.exe" "%1""#; 2],
        "the file goes in as one quoted argument"
    );
}

#[test]
fn off_removes_exactly_the_studios_entries() {
    let mut reg = FakeReg::default();
    for k in &KINDS {
        reg = reg
            .with(
                &["query", &format!(r"{CLASSES}\{}", k.ext), "/ve"],
                k.prog_id,
            )
            .with(
                &[
                    "query",
                    &format!(r"{CLASSES}\{}\OpenWithProgids", k.ext),
                    "/v",
                    k.prog_id,
                ],
                "",
            )
            .with(&["query", &format!(r"{CLASSES}\{}", k.prog_id)], "")
            // Emptied by the removals above: nothing else was in them.
            .with(
                &["query", &format!(r"{CLASSES}\{}\OpenWithProgids", k.ext)],
                "",
            )
            .with(&["query", &format!(r"{CLASSES}\{}", k.ext)], "");
    }
    turn_off(&reg.run()).unwrap();
    let mut want = Vec::new();
    for (ext, prog_id) in [(".sah", SAH), (".patch", PATCH)] {
        want.push(args(&[
            "delete",
            &format!(r"HKCU\Software\Classes\{ext}"),
            "/ve",
            "/f",
        ]));
        want.push(args(&[
            "delete",
            &format!(r"HKCU\Software\Classes\{ext}\OpenWithProgids"),
            "/v",
            prog_id,
            "/f",
        ]));
        want.push(args(&[
            "delete",
            &format!(r"HKCU\Software\Classes\{ext}\OpenWithProgids"),
            "/f",
        ]));
        want.push(args(&[
            "delete",
            &format!(r"HKCU\Software\Classes\{ext}"),
            "/f",
        ]));
        want.push(args(&[
            "delete",
            &format!(r"HKCU\Software\Classes\{prog_id}"),
            "/f",
        ]));
    }
    assert_eq!(reg.changes(), want);
}

#[test]
fn off_leaves_a_key_that_still_holds_anything_else() {
    // The studio's Open with value goes; another program's value beside it keeps the key, and so its extension.
    let with = r"HKCU\Software\Classes\.patch\OpenWithProgids";
    let reg = FakeReg::default()
        .with(&["query", with, "/v", PATCH], "")
        .with(&["query", with], "OtherApp.patch")
        .with(&["query", r"HKCU\Software\Classes\.patch"], "");
    turn_off(&reg.run()).unwrap();
    assert_eq!(reg.changes(), [args(&["delete", with, "/v", PATCH, "/f"])]);
    // A key the studio did not empty is never asked about, even an empty one.
    let reg = FakeReg::default().with(&["query", r"HKCU\Software\Classes\.sah"], "");
    turn_off(&reg.run()).unwrap();
    assert!(reg.changes().is_empty(), "{:?}", reg.changes());
}

#[test]
fn a_default_whose_program_is_gone_is_free_and_said() {
    // .patch names a program no longer registered (no HKCR\Gone.patch): Windows passes it over.
    let reg = FakeReg::default().with(&["query", r"HKCR\.patch", "/ve"], "Gone.patch");
    let words = turn_on(&reg.run(), Path::new(EXE)).unwrap();
    assert!(
        reg.calls().contains(&args(&["query", r"HKCR\Gone.patch"])),
        "it looked for the program first"
    );
    assert!(reg.changes().contains(&args(&[
        "add",
        r"HKCU\Software\Classes\.patch",
        "/ve",
        "/d",
        PATCH,
        "/f"
    ])));
    assert_eq!(
        words[1],
        ".patch files were set to open in Gone.patch, which is no longer installed; they open in the studio on a \
         double click."
    );
}

#[test]
fn a_failed_off_says_what_stays_removed() {
    // Call 1 removes .sah's default; call 3, the Open with value, fails.
    let reg = FakeReg {
        fail: Some(3),
        ..FakeReg::default()
    }
    .with(&["query", r"HKCU\Software\Classes\.sah", "/ve"], SAH)
    .with(
        &[
            "query",
            r"HKCU\Software\Classes\.sah\OpenWithProgids",
            "/v",
            SAH,
        ],
        "",
    );
    let e = turn_off(&reg.run()).unwrap_err();
    assert!(e.message.contains("Access is denied"), "{}", e.message);
    assert!(
        e.message
            .ends_with("The studio's entries removed before it stay removed."),
        "{}",
        e.message
    );
    // Nothing removed yet: no such words.
    let reg = FakeReg {
        fail: Some(1),
        ..FakeReg::default()
    }
    .with(&["query", r"HKCU\Software\Classes\.sah", "/ve"], SAH);
    let e = turn_off(&reg.run()).unwrap_err();
    assert!(!e.message.contains("stay removed"), "{}", e.message);
}

#[test]
fn off_with_nothing_of_the_studios_there_changes_nothing() {
    let reg = FakeReg::default();
    let words = turn_off(&reg.run()).unwrap();
    assert!(reg.changes().is_empty(), "{:?}", reg.changes());
    assert!(!reg.calls().is_empty(), "it looked first");
    assert_eq!(
        words,
        ["Nothing of the studio's was in Windows' file types."]
    );
}

#[test]
fn another_programs_kind_is_left_as_it_is_and_said() {
    // .patch belongs to another program (its default), .sah to the user's own choice in Open with.
    let reg = FakeReg::default()
        .with(&["query", r"HKCR\.patch", "/ve"], "OtherApp.patch")
        .with(&["query", r"HKCR\OtherApp.patch"], "OtherApp")
        .with(&["query", &choice(".sah"), "/v", "ProgId"], "Notepad.sah");
    let words = turn_on(&reg.run(), Path::new(EXE)).unwrap();
    // The studio's ProgID and Open with entries are written; neither kind's default is.
    let changes = reg.changes();
    assert!(
        !changes
            .iter()
            .any(|c| c[1] == r"HKCU\Software\Classes\.patch" && c[2] == "/ve"),
        "{changes:?}"
    );
    assert!(
        changes
            .iter()
            .any(|c| c[1] == r"HKCU\Software\Classes\.patch\OpenWithProgids")
    );
    assert!(
        !changes
            .iter()
            .flatten()
            .any(|a| a.contains("OtherApp") || a.contains("Notepad")),
        "{changes:?}"
    );
    assert_eq!(
        words,
        [
            format!(
                ".sah files open in Notepad.sah, as chosen in Windows' Open with; that is left as it is. To open \
                 them in the studio, choose {} in Open with and pick Always.",
                crate::edition::NAME
            ),
            format!(
                ".patch files open in OtherApp.patch; that is left as it is. To open them in the studio, choose {} \
                 in Open with and pick Always.",
                crate::edition::NAME
            ),
        ]
    );
}

#[test]
fn the_newer_user_choice_is_read_first() {
    let latest = format!("{}Latest", choice(".sah"));
    let reg = FakeReg::default()
        .with(&["query", &latest, "/v", "ProgId"], "Photos.sah")
        .with(&["query", &choice(".sah"), "/v", "ProgId"], "Notepad.sah");
    let words = turn_on(&reg.run(), Path::new(EXE)).unwrap();
    assert!(
        words[0].starts_with(".sah files open in Photos.sah, as chosen"),
        "{}",
        words[0]
    );
    let older = args(&["query", &choice(".sah"), "/v", "ProgId"]);
    assert!(!reg.calls().contains(&older));
}

#[test]
fn the_switch_reads_windows_not_the_preferences() {
    let open = format!("\"{EXE}\" \"%1\"");
    let sah = command_key(SAH);
    let patch = command_key(PATCH);
    // Both kinds start this copy (case aside): on. Only queries run.
    let reg = FakeReg::default()
        .with(&["query", &sah, "/ve"], &open)
        .with(&["query", &patch, "/ve"], &open.to_uppercase());
    let now = state(&reg.run(), Path::new(EXE)).unwrap();
    assert_eq!(
        now,
        Associated {
            on: true,
            words: vec![]
        }
    );
    assert!(reg.changes().is_empty(), "{:?}", reg.changes());
    // Nothing there, as after another copy's Off: off.
    let now = state(&FakeReg::default().run(), Path::new(EXE)).unwrap();
    assert_eq!(
        now,
        Associated {
            on: false,
            words: vec![]
        }
    );
    // One starts a studio at another path (this one moved): off, and said.
    let reg = FakeReg::default()
        .with(&["query", &sah, "/ve"], r#""D:\Old\data-studio.exe" "%1""#)
        .with(&["query", &patch, "/ve"], &open);
    let now = state(&reg.run(), Path::new(EXE)).unwrap();
    assert!(!now.on);
    assert_eq!(
        now.words,
        [
            "Windows opens these files in a studio at another path; turn this on to open them in this one."
        ]
    );
    // A letter outside ASCII, as reg.exe's code page prints it read as UTF-8, still matches.
    let exe = "C:\\Users\\J\u{f6}rg\\data-studio.exe";
    let printed = "\"C:\\Users\\J\u{fffd}rg\\data-studio.exe\" \"%1\"";
    let reg = FakeReg::default()
        .with(&["query", &sah, "/ve"], printed)
        .with(&["query", &patch, "/ve"], printed);
    assert!(state(&reg.run(), Path::new(exe)).unwrap().on);
}

#[test]
fn off_keeps_every_other_programs_keys() {
    // Another program's default and Open with value, and a ProgID key the studio does not have.
    let reg = FakeReg::default()
        .with(
            &["query", r"HKCU\Software\Classes\.patch", "/ve"],
            "OtherApp.patch",
        )
        .with(
            &["query", r"HKCU\Software\Classes\.sah", "/ve"],
            "(value not set)",
        );
    turn_off(&reg.run()).unwrap();
    assert!(reg.changes().is_empty(), "{:?}", reg.changes());
}

#[test]
fn a_failed_on_takes_back_what_it_wrote_and_keeps_the_setting_off() {
    let dir = settings();
    // Call 5 is .sah's Open with value.
    let reg = FakeReg {
        fail: Some(5),
        ..FakeReg::default()
    }
    .with(&["query", &format!(r"HKCU\Software\Classes\{SAH}")], "");
    let e = set(dir.path(), true, &reg.run(), Path::new(EXE)).unwrap_err();
    assert!(e.message.contains("Access is denied"), "{}", e.message);
    assert!(
        e.message.ends_with("What it wrote is taken back."),
        "{}",
        e.message
    );
    let changes = reg.changes();
    assert_eq!(
        changes.last().unwrap(),
        &args(&["delete", &format!(r"HKCU\Software\Classes\{SAH}"), "/f"]),
        "{changes:?}"
    );
    assert!(!prefs::load(dir.path()).unwrap().associate);
}

#[test]
fn the_setting_follows_on_and_off() {
    let dir = settings();
    assert!(
        !prefs::load(dir.path()).unwrap().associate,
        "off by default"
    );
    let reg = FakeReg::default();
    let on = set(dir.path(), true, &reg.run(), Path::new(EXE)).unwrap();
    assert!(on.on && prefs::load(dir.path()).unwrap().associate);
    let off = set(dir.path(), false, &reg.run(), Path::new(EXE)).unwrap();
    assert!(!off.on && !prefs::load(dir.path()).unwrap().associate);
}

#[test]
fn a_refused_preferences_file_runs_no_reg_exe() {
    let dir = settings();
    std::fs::write(dir.path().join(prefs::PREFS_FILE), "{nope").unwrap();
    let reg = FakeReg::default();
    assert!(set(dir.path(), true, &reg.run(), Path::new(EXE)).is_err());
    assert!(reg.calls().is_empty());
}

#[test]
fn a_test_never_runs_reg_exe() {
    let e = reg(&args(&["query", r"HKCR\.sah", "/ve"])).unwrap_err();
    assert!(e.message.contains("never runs reg.exe"), "{}", e.message);
}

#[test]
fn the_started_file_is_given_once() {
    let launched = Launched::new(Some(PathBuf::from(r"C:\Client\data.sah")));
    assert_eq!(launched.take(), Some(PathBuf::from(r"C:\Client\data.sah")));
    assert_eq!(launched.take(), None);
    assert_eq!(Launched::new(None).take(), None);
}

#[test]
fn the_prog_ids_are_the_studios_own() {
    let want = ["DataStudio.Sah", "DataStudio.Patch"];
    assert_eq!([SAH, PATCH], want);
}
