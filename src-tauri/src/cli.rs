//! What the exe does with its arguments before anything of the application starts: the script host child, a file to open,
//! or a refusal. Any argument takes this path, so a misspelt one exits 2 rather than opening the window.

use std::ffi::OsString;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use studio_formats::model::fbx_host;

use crate::commands::legacy_open::{KEY_FILE_REFUSED, is_key_file};

pub const EXIT_USAGE: i32 = 2;

const EXE: &str = "data-studio";
const USAGE: &str = "data-studio.exe [<data.sah> | <file.patch>]\n  --map-commands | --map-read <client> <map>\n  \
                     --inspect | --validate | --roundtrip | --map-check | --test-structural | --test-edits | \
                     --test-terrain | --test-dungeon | --test-water <client | folder | file.wld> [ep6 | ep8]\n  \
                     --test-all <client | folder | file> [ep6 | ep8]\n  --test-svmap <file.svmap | folder | \
                     client>\n  --test-effects <file.eft | folder | client>\n  --benchmark <file.wld | folder | \
                     client> [ep6 | ep8]\n  --screenshot <client folder>\\world\\<N>.wld <out.png> | --screenshot \
                     <client | folder> <N> <out.png>\n  --test-gizmos\n(world-editor.exe beside this exe takes the \
                     same starts and prints to the console it was started from)";

/// Runs what `args` (the exe's name first) ask for and gives its exit code; `None` starts the window.
///
/// Three starts are the studio's own: [`studio_script::HOST_ARG`] alone makes this process the jailed script host
/// child ([`studio_script::host_main`]), [`fbx_host::HOST_ARG`] alone the jailed reader of one `.fbx`
/// ([`fbx_host::host_main`]), and [`studio_script::CLEANUP_ARG`] alone removes their AppContainer profile (the
/// uninstaller's, exit 0 always). Any other start, the GUI's or a command's, first sets scripts to run in that
/// child ([`start_isolation`]).
pub fn main_from_args(args: impl IntoIterator<Item = OsString>) -> Option<i32> {
    let args: Vec<OsString> = args.into_iter().skip(1).collect();
    match args.as_slice() {
        // The 3D map view's own process (`game_view::service`): it runs no script and opens no window.
        [arg, rest @ ..] if arg == crate::game_view::WORLD_VIEW_ARG => {
            return Some(studio_worldview::run(rest));
        }
        [arg] if arg == studio_script::HOST_ARG => return Some(studio_script::host_main()),
        [arg] if arg == fbx_host::HOST_ARG => return Some(fbx_host::host_main()),
        [arg] if arg == studio_script::CLEANUP_ARG => return Some(script_host_cleanup()),
        _ => {}
    }
    start_isolation();
    command(args)
}

/// Removes the script host's AppContainer profile. The uninstaller runs it and must not stop on it: 0 always.
fn script_host_cleanup() -> i32 {
    // The `.fbx` reader's profile goes with it; one that was never made is no failure.
    if let Err(e) = fbx_host::cleanup() {
        eprintln!("The .fbx reader's AppContainer profile could not be removed: {e}");
    }
    if let Err(e) = studio_script::cleanup() {
        let _ = writeln!(
            std::io::stderr(),
            "{EXE}: the script host's AppContainer profile was not removed: {e}"
        );
    }
    0
}

/// Every script of the studio runs in the jailed script host child, this exe started with [`studio_script::HOST_ARG`]
/// (`docs/script-abi.md` of studio-script, Isolation), and never in this process: when the child cannot be prepared
/// isolation stays set, and each script then fails with the reason. Unit tests call [`main_from_args`] from a test exe
/// that is no script host, so they leave the setting alone.
fn start_isolation() {
    if cfg!(test) {
        return;
    }
    match std::env::current_exe() {
        // An error here comes back, with its reason, from every script the studio runs.
        Ok(exe) => drop(studio_script::isolate_with(exe)),
        Err(_) => studio_script::set_isolation(studio_script::Isolation::Child(
            studio_script::HostOptions::new(""),
        )),
    }
}

/// A file to open, or a refusal.
fn command(args: Vec<OsString>) -> Option<i32> {
    // A session outside the studio reads the map commands and a map's rows (map_cli.rs).
    match map_cli::run(&args) {
        Some(Ok(text)) => return Some(print_out(&text)),
        Some(Err(words)) => {
            let _ = writeln!(std::io::stderr(), "{EXE}: {words}");
            return Some(EXIT_USAGE);
        }
        None => {}
    }
    // Every map of a client or a folder, read and tried in memory (map_check.rs): 1 when one is refused or fails.
    // So are a server's maps (svmap_check.rs) and a client's effects (effect_check.rs); a map is timed (bench.rs).
    type Check = fn(&[OsString]) -> Option<Result<(String, bool), String>>;
    // The 3D view's own arithmetic runs in the program's page, in a window that is not shown (self_test.rs).
    let checks: [Check; 7] = [
        crate::self_test::run,
        test_all::run,
        map_check::run,
        svmap_check::run,
        effect_check::run,
        bench::run,
        screenshot::run,
    ];
    for check in checks {
        match check(&args) {
            Some(Ok((text, failed))) => return Some(print_out(&text).max(i32::from(failed))),
            Some(Err(words)) => {
                let _ = writeln!(std::io::stderr(), "{EXE}: {words}");
                return Some(EXIT_USAGE);
            }
            None => {}
        }
    }
    match launch_file(&args) {
        Some(Ok(_)) => return None,
        Some(Err(words)) => {
            let _ = writeln!(std::io::stderr(), "{EXE}: {words}");
            return Some(EXIT_USAGE);
        }
        None => {}
    }
    (!args.is_empty()).then(|| {
        let _ = writeln!(std::io::stderr(), "{EXE}: no such start\nusage: {USAGE}");
        EXIT_USAGE
    })
}

/// `text` on stdout: 0, or 1 when it cannot be written (a closed pipe).
fn print_out(text: &str) -> i32 {
    let mut out = std::io::stdout().lock();
    i32::from(writeln!(out, "{text}").and_then(|()| out.flush()).is_err())
}

/// A start with one argument that is no flag, as a double click on a `.sah` or `.patch` starts
/// the studio once the association is on (`"<exe>" "%1"`): the file, made absolute, for the GUI to open. Refused in
/// words when it is key material or lies in a `Keys` folder (by its name, before any file call, in words naming no
/// path: [`KEY_FILE_REFUSED`]), is of another kind, is a folder or is not there. `None` for any other start.
pub fn launch_file(args: &[OsString]) -> Option<Result<PathBuf, String>> {
    let [arg] = args else { return None };
    let text = arg.to_string_lossy();
    (!text.is_empty() && !text.starts_with('-')).then(|| launchable(&text))
}

fn launchable(text: &str) -> Result<PathBuf, String> {
    if is_key_file(Path::new(text)) {
        return Err(KEY_FILE_REFUSED.to_owned());
    }
    let kind = Path::new(text)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(kind.as_deref(), Some("sah" | "patch")) {
        return Err(format!(
            "{text} is not a client archive (.sah) or a patch (.patch), the files the studio opens from Windows\n\
             usage: {USAGE}"
        ));
    }
    let path = std::path::absolute(text).map_err(|e| format!("{text} cannot be read: {e}"))?;
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() => Ok(path),
        Ok(_) => Err(format!("{text} is a folder, not a file")),
        Err(e) if e.kind() == ErrorKind::NotFound => Err(format!("{text} does not exist")),
        Err(e) => Err(format!("{text} cannot be read: {e}")),
    }
}

mod bench;
mod effect_check;
mod map_check;
mod map_cli;
mod map_trials;
mod screenshot;
mod source;
mod svmap_check;
mod test_all;

#[cfg(test)]
mod launch_tests;
