//! `.sah` and `.patch` opened by a double click, opt-in (off until the user turns it on in
//! Settings). The entries are the current user's, under `HKCU\Software\Classes`, written and removed through `reg.exe`.
//!
//! Microsoft's documented layout (learn.microsoft.com/windows/win32/shell: "Programmatic Identifiers" (fa-progids),
//! "File Types" (fa-file-types), "Registry entries for static verbs" (context-menu-handlers)):
//! - `<ProgID>` (Default) = a friendly name; `<ProgID>\shell\open\command` (Default) = `"<exe>" "%1"`;
//! - `.<ext>\OpenWithProgids` holds one REG_NONE value per ProgID: the program shows in Open with, and the extension's
//!   own default (another program's) is left alone;
//! - `.<ext>` (Default) = the ProgID a double click uses, read through `HKEY_CLASSES_ROOT` (the user's classes over the
//!   machine's); a choice the user made in Open with (`...\Explorer\FileExts\.<ext>\UserChoice`, `ProgId`) wins over it.
//!
//! On: the studio's own ProgID and Open with entry always; the extension's default only while no other program holds
//! it (none, or already this studio's). Another program's default or the user's own choice is never written over: the
//! words say which program opens the kind, and that choosing the studio in Open with (Always) makes it the studio.
//! Off: removes only what names this studio's ProgID (the ProgID's key, its Open with value, and the extension's default
//! when it is that ProgID), and a key that this left empty; every other key and value stays. A failed On takes back
//! what it wrote. The switch shows what Windows has ([`state`]), not the preferences.
//!
//! No change notice is sent to the shell (`SHChangeNotify` needs unsafe code, which the workspace forbids): Windows may
//! only pick up the change after the user signs out and back in, or after a restart.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;

use crate::commands::project::blocking;
use crate::error::{CommandError, CommandResult};
use crate::prefs;

/// The user's classes, where the studio writes.
const CLASSES: &str = r"HKCU\Software\Classes";

/// One kind the studio opens from Windows.
struct Kind {
    ext: &'static str,
    /// The studio's own ProgID for it.
    prog_id: &'static str,
    /// Its name in Windows.
    name: &'static str,
}

const PROG_IDS: [&str; 2] = ["DataStudio.Sah", "DataStudio.Patch"];

const KINDS: [Kind; 2] = [
    Kind {
        ext: ".sah",
        prog_id: PROG_IDS[0],
        name: "Shaiya client archive",
    },
    Kind {
        ext: ".patch",
        prog_id: PROG_IDS[1],
        name: "Shaiya patch",
    },
];

/// What `reg.exe` answered: whether it succeeded, and what it printed.
#[derive(Debug, Clone, Default)]
pub(crate) struct Answer {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

/// Runs `reg.exe` with these arguments: [`reg`], or a test's fake.
pub(crate) type Runner<'a> = &'a dyn Fn(&[String]) -> CommandResult<Answer>;

/// The setting as it now is, and what Windows does with each kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Associated {
    pub on: bool,
    pub words: Vec<String>,
}

/// Turns the association on or off and keeps the choice in the preferences. Refused (an unreadable or newer
/// preferences file, or `reg.exe` refusing a change), the setting stays as it was.
pub(crate) fn set(
    settings: &Path,
    on: bool,
    run: Runner<'_>,
    exe: &Path,
) -> CommandResult<Associated> {
    let mut words = Vec::new();
    prefs::update_with(settings, |p| {
        words = if on {
            turn_on(run, exe)?
        } else {
            turn_off(run)?
        };
        p.associate = on;
        Ok(())
    })?;
    tracing::info!(
        "opening .sah and .patch from Windows turned {}",
        if on { "on" } else { "off" }
    );
    Ok(Associated { on, words })
}

/// Writes the studio's entries for each kind; see the module. Refused part way, what it wrote is taken back.
pub(crate) fn turn_on(run: Runner<'_>, exe: &Path) -> CommandResult<Vec<String>> {
    let mut words = Vec::new();
    for kind in &KINDS {
        match on_one(run, exe, kind) {
            Ok(said) => words.push(said),
            Err(e) => {
                return Err(match turn_off(run) {
                    Ok(_) => CommandError::new(
                        e.code,
                        format!("{} What it wrote is taken back.", e.message),
                    ),
                    Err(back) => CommandError::new(
                        e.code,
                        format!(
                            "{}; taking back what was written failed too: {}",
                            e.message, back.message
                        ),
                    ),
                });
            }
        }
    }
    Ok(words)
}

fn always() -> String {
    format!(
        "To open them in the studio, choose {} in Open with and pick Always.",
        crate::edition::NAME
    )
}

/// One kind: who opens it now is read first, then the studio's ProgID and Open with entry are written, and the
/// extension's default only while no other program holds it.
fn on_one(run: Runner<'_>, exe: &Path, kind: &Kind) -> CommandResult<String> {
    let other = |v: Option<String>| v.filter(|v| !v.eq_ignore_ascii_case(kind.prog_id));
    // Newer Windows 11 keeps the user's choice in UserChoiceLatest, read first.
    let mut choice = None;
    for name in ["UserChoiceLatest", "UserChoice"] {
        let key = format!(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{}\{name}",
            kind.ext
        );
        choice = other(value(run, &["query", &key, "/v", "ProgId"])?);
        if choice.is_some() {
            break;
        }
    }
    let default = other(value(
        run,
        &["query", &format!(r"HKCR\{}", kind.ext), "/ve"],
    )?);
    // A default naming a program that is no longer registered holds nothing; Windows passes it over.
    let gone = match &default {
        Some(owner) => !found(run, &["query", &format!(r"HKCR\{owner}")])?,
        None => false,
    };
    let prog = format!(r"{CLASSES}\{}", kind.prog_id);
    change(run, &["add", &prog, "/ve", "/d", kind.name, "/f"])?;
    let open = open_command(exe);
    let command = format!(r"{prog}\shell\open\command");
    change(run, &["add", &command, "/ve", "/d", &open, "/f"])?;
    let with = format!(r"{CLASSES}\{}\OpenWithProgids", kind.ext);
    change(
        run,
        &["add", &with, "/v", kind.prog_id, "/t", "REG_NONE", "/f"],
    )?;
    if default.is_none() || gone {
        let ext = format!(r"{CLASSES}\{}", kind.ext);
        change(run, &["add", &ext, "/ve", "/d", kind.prog_id, "/f"])?;
    }
    let ext = kind.ext;
    Ok(match (choice, default) {
        (Some(chosen), _) => format!(
            "{ext} files open in {chosen}, as chosen in Windows' Open with; that is left as it is. {}",
            always()
        ),
        (None, Some(owner)) if gone => format!(
            "{ext} files were set to open in {owner}, which is no longer installed; they open in the studio on a \
             double click."
        ),
        (None, Some(owner)) => {
            format!(
                "{ext} files open in {owner}; that is left as it is. {}",
                always()
            )
        }
        (None, None) => format!("{ext} files open in the studio on a double click."),
    })
}

/// Removes what names the studio's ProgIDs; see the module. Every other key and value stays.
pub(crate) fn turn_off(run: Runner<'_>) -> CommandResult<Vec<String>> {
    let mut removed = false;
    if let Err(e) = KINDS
        .iter()
        .try_for_each(|kind| off_one(run, kind, &mut removed))
    {
        // Refused part way, the words say what is already gone.
        return Err(match removed {
            true => CommandError::new(
                e.code,
                format!(
                    "{} The studio's entries removed before it stay removed.",
                    e.message
                ),
            ),
            false => e,
        });
    }
    Ok(vec![
        if removed {
            "The studio's entries for .sah and .patch are removed; nothing else was changed."
        } else {
            "Nothing of the studio's was in Windows' file types."
        }
        .to_owned(),
    ])
}

/// One kind's Off; `removed` is set once anything is removed.
fn off_one(run: Runner<'_>, kind: &Kind, removed: &mut bool) -> CommandResult<()> {
    let ext = format!(r"{CLASSES}\{}", kind.ext);
    let mut emptied = false;
    let ours =
        value(run, &["query", &ext, "/ve"])?.is_some_and(|v| v.eq_ignore_ascii_case(kind.prog_id));
    if ours {
        change(run, &["delete", &ext, "/ve", "/f"])?;
        *removed = true;
        emptied = true;
    }
    let with = format!(r"{ext}\OpenWithProgids");
    if found(run, &["query", &with, "/v", kind.prog_id])? {
        change(run, &["delete", &with, "/v", kind.prog_id, "/f"])?;
        *removed = true;
        emptied |= remove_if_empty(run, &with)?;
    }
    if emptied {
        remove_if_empty(run, &ext)?;
    }
    let prog = format!(r"{CLASSES}\{}", kind.prog_id);
    if found(run, &["query", &prog])? {
        change(run, &["delete", &prog, "/f"])?;
        *removed = true;
    }
    Ok(())
}

/// Removes `key`, one the studio has just emptied, when reg.exe lists nothing in it (no value, no
/// subkey: only the key's own name). Anything else listed, or an answer read otherwise, keeps it.
fn remove_if_empty(run: Runner<'_>, key: &str) -> CommandResult<bool> {
    let answer = run(&owned(&["query", key]))?;
    let name = key.replacen(r"HKCU\", r"HKEY_CURRENT_USER\", 1);
    let empty = answer.ok
        && answer
            .out
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .all(|line| line.eq_ignore_ascii_case(&name));
    if empty {
        change(run, &["delete", key, "/f"])?;
    }
    Ok(empty)
}

/// What Windows has now: on when both kinds' open commands start this copy of the studio. The
/// switch shows this, so another copy's Off, or a studio moved since, shows as off.
pub(crate) fn state(run: Runner<'_>, exe: &Path) -> CommandResult<Associated> {
    let open = open_command(exe);
    let (mut on, mut elsewhere) = (true, false);
    for kind in &KINDS {
        let key = format!(r"{CLASSES}\{}\shell\open\command", kind.prog_id);
        match value(run, &["query", &key, "/ve"])? {
            Some(found) if same(&found, &open) => {}
            Some(_) => (on, elsewhere) = (false, true),
            None => on = false,
        }
    }
    let words = elsewhere.then(|| {
        "Windows opens these files in a studio at another path; turn this on to open them in this one.".to_owned()
    });
    Ok(Associated {
        on,
        words: words.into_iter().collect(),
    })
}

/// The open command for `exe`: the program and the file, each quoted.
fn open_command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// Two commands alike, case and letters outside ASCII aside: reg.exe prints in the console's code page, read as UTF-8.
/// shortcut: paths that differ only in such letters compare alike; reading the value through the registry API would end
/// it, if a crate for it is ever allowed.
fn same(a: &str, b: &str) -> bool {
    let plain = |s: &str| -> String { s.chars().filter(char::is_ascii).collect() };
    plain(a).eq_ignore_ascii_case(&plain(b))
}

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// Whether reg.exe finds the key or value the query names.
fn found(run: Runner<'_>, args: &[&str]) -> CommandResult<bool> {
    Ok(run(&owned(args))?.ok)
}

/// The value a query finds; `None` when it finds none, or the value is not set.
fn value(run: Runner<'_>, args: &[&str]) -> CommandResult<Option<String>> {
    let answer = run(&owned(args))?;
    Ok(answer.ok.then(|| value_in(&answer.out)).flatten())
}

/// The value in reg.exe's answer, `    <name>    REG_SZ    <value>`. A value in brackets is reg.exe's own words for a
/// value that is not set (`(value not set)`, in the language of Windows): no ProgID holds a bracket.
fn value_in(out: &str) -> Option<String> {
    let line = out.lines().find(|line| line.contains("    REG_"))?;
    let typed = line[line.find("    REG_")?..].trim_start();
    let value = typed
        .split_once(char::is_whitespace)
        .map_or("", |(_, v)| v.trim());
    (!value.is_empty() && !value.starts_with('(')).then(|| value.to_owned())
}

/// Runs a change; refused, reg.exe's own words say why.
fn change(run: Runner<'_>, args: &[&str]) -> CommandResult<()> {
    let answer = run(&owned(args))?;
    if answer.ok {
        return Ok(());
    }
    Err(CommandError::new(
        "io",
        format!(
            "Windows did not take the change to {}: {}",
            args[1],
            answer.err.trim()
        ),
    ))
}

/// The file the studio was started with ([`crate::cli::launch_file`]), given to the window once.
pub struct Launched(Mutex<Option<PathBuf>>);

impl Launched {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self(Mutex::new(file))
    }

    fn take(&self) -> Option<PathBuf> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[tauri::command]
pub async fn legacy_associate_set(on: bool) -> CommandResult<Associated> {
    blocking(move || set(&crate::prefs::config_dir()?, on, &reg, &own_exe()?)).await
}

/// What Windows has now for this copy of the studio ([`state`]): reg.exe queries only.
#[tauri::command]
pub async fn legacy_associate_get() -> CommandResult<Associated> {
    blocking(|| state(&reg, &own_exe()?)).await
}

fn own_exe() -> CommandResult<PathBuf> {
    std::env::current_exe()
        .map_err(|e| CommandError::new("io", format!("the studio's own path cannot be read: {e}")))
}

/// The `.sah` or `.patch` the studio was started with, once; `None` after that, or when it was started without one.
#[tauri::command]
pub fn legacy_launched(launched: tauri::State<'_, Launched>) -> Option<PathBuf> {
    launched.take()
}

/// Runs `System32\reg.exe` with `args`, without a window. Never in a test: tests give a fake runner.
pub(crate) fn reg(args: &[String]) -> CommandResult<Answer> {
    if cfg!(test) {
        return Err(CommandError::new("internal", "a test never runs reg.exe"));
    }
    let windows =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let program = windows.join("System32").join("reg.exe");
    let mut command = std::process::Command::new(&program);
    // Each argument goes in as one, quoted where it holds a space or a quote (the open command's `"<exe>" "%1"`).
    command.args(args).stdin(std::process::Stdio::null());
    crate::process::no_window(&mut command);
    let out = command.output().map_err(|e| {
        CommandError::new("io", format!("{} did not start: {e}", program.display()))
    })?;
    Ok(Answer {
        ok: out.status.success(),
        out: String::from_utf8_lossy(&out.stdout).into_owned(),
        err: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

#[cfg(test)]
mod tests;
