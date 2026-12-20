//! `world-editor.exe`: the world editor's headless diagnostic tool, as a console program beside `data-studio.exe`.
//!
//! The studio's own exe is a window program: started from a console it prints nothing there, and the console does not
//! wait for it. This one is a console program that starts the studio's exe beside it with the same arguments, hands it
//! this console's input and output, waits for it, and ends with its exit code. So `world-editor --inspect <map.wld>`
//! prints its report where it was typed, and a script can test the code it ends with. Every check is the studio's own
//! (`src/cli.rs` and its modules); nothing is done here but the start. A studio that ends with a code that is none of
//! its own (it stopped on an error, or was stopped) is said in words, and this program ends with 3.
//!
//! It takes the headless starts only, each of which begins with `--`: with no argument, or a file to open, it says how
//! it is used and ends with 2, as the studio does for a start it does not know.

use std::path::PathBuf;
use std::process::{Command, ExitCode};

const STUDIO: &str = if cfg!(windows) {
    "data-studio.exe"
} else {
    "data-studio"
};
const EXIT_USAGE: u8 = 2;

/// The studio's exe: the one beside this exe.
fn studio() -> Result<PathBuf, String> {
    let own = std::env::current_exe().map_err(|e| format!("its own path is not known: {e}"))?;
    let studio = own.with_file_name(STUDIO);
    match studio.is_file() {
        true => Ok(studio),
        false => Err(format!(
            "{} is not beside it: world-editor starts the studio's own exe",
            studio.display()
        )),
    }
}

/// Whether `args` are a headless start: the first begins with `--`.
fn headless(args: &[std::ffi::OsString]) -> bool {
    (args.first()).is_some_and(|a| a.to_string_lossy().starts_with("--"))
}

/// The code this program ends with when the studio ended with none of its own (0, 1 for a failed check, 2 for a start
/// it does not know): it stopped on an error of the program, or was stopped from outside.
const EXIT_STOPPED: u8 = 3;

/// The exit code of a child that ended with `code`: its own, when it is one the studio ends with; else
/// [`EXIT_STOPPED`], with what it ended with said in words.
fn exit_code(code: Option<i32>) -> Result<u8, String> {
    match code {
        Some(code @ 0..=2) => Ok(code as u8),
        Some(code) => Err(format!(
            "the studio stopped with the code {code} ({code:#x}), which is none of its own"
        )),
        None => Err("the studio was stopped from outside".to_owned()),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !headless(&args) {
        eprintln!(
            "world-editor: give a headless start, such as --inspect <map.wld> or --test-all <client>.\n\
             Any start it does not know prints the whole list, so does: world-editor --help\n\
             To open the window, or a file in it, start {STUDIO}."
        );
        return ExitCode::from(EXIT_USAGE);
    }
    let studio = match studio() {
        Ok(studio) => studio,
        Err(why) => {
            eprintln!("world-editor: {why}");
            return ExitCode::from(1);
        }
    };
    // The child takes this console's input, output and errors as they are.
    match Command::new(&studio).args(&args).status() {
        Ok(status) => match exit_code(status.code()) {
            Ok(code) => ExitCode::from(code),
            Err(why) => {
                eprintln!("world-editor: {why}");
                ExitCode::from(EXIT_STOPPED)
            }
        },
        Err(e) => {
            eprintln!("world-editor: {} does not start: {e}", studio.display());
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_a_start_that_begins_with_two_dashes_is_passed_on() {
        let args = |list: &[&str]| list.iter().map(Into::into).collect::<Vec<_>>();
        assert!(headless(&args(&["--inspect", "a.wld"])));
        assert!(headless(&args(&["--help"])));
        assert!(!headless(&args(&[])));
        assert!(!headless(&args(&["data.sah"])));
        assert!(!headless(&args(&["-x"])));
    }

    #[test]
    fn the_exit_code_is_the_childs_and_a_stop_that_is_none_of_its_own_is_said() {
        assert_eq!(exit_code(Some(0)), Ok(0));
        assert_eq!(exit_code(Some(1)), Ok(1));
        assert_eq!(exit_code(Some(2)), Ok(2));
        // A crash, a panic's 101 and a stop from outside are not a failed check: they are said, and end with 3.
        let why = exit_code(Some(-1_073_741_819)).unwrap_err();
        assert!(why.contains("0xc0000005"), "{why}");
        assert!(exit_code(Some(101)).unwrap_err().contains("101"));
        assert_eq!(
            exit_code(None).unwrap_err(),
            "the studio was stopped from outside"
        );
    }
}
