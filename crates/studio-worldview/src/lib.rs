//! The game view's renderer: draws an old client's map (a `data.sah`/`data.saf` pair or a folder of its files) with
//! Direct3D 11 into two textures shared with the studio, and speaks the view protocol, version 1, on stdin and stdout.
//! The studio runs it as a child process: `data-studio.exe --world-view --about|--hardware|--warp`.
//!
//! Every Windows call is in `win.rs`, the one file of the crate that may lift Rust's memory checks. Other systems build
//! the crate, and [`run`] there says the view runs on Windows only.

#![cfg_attr(not(windows), allow(dead_code))]

use std::ffi::OsString;

mod actors;
mod counters;
mod cull;
mod effects;
mod pick;
mod pick_tree;
mod protocol;
mod scene;
mod view;

#[cfg(windows)]
mod session;
#[cfg(windows)]
mod win;

/// `args`: the arguments after `--world-view` (`--about`, `--hardware` or `--warp`). Returns the process exit code.
pub fn run(args: &[OsString]) -> i32 {
    let mode = args.first().and_then(|a| a.to_str());
    if !cfg!(windows) {
        eprintln!("The world view runs on Windows only");
        return 1;
    }
    match mode {
        Some("--about") => {
            println!("{}", protocol::about());
            0
        }
        #[cfg(windows)]
        Some("--hardware") => serve_stdio(false),
        #[cfg(windows)]
        Some("--warp") => serve_stdio(true),
        _ => {
            eprintln!("world view: give --about, --hardware or --warp");
            2
        }
    }
}

/// Requests from stdin, read on their own thread; protocol lines to stdout, each ending in `\n`.
#[cfg(windows)]
fn serve_stdio(warp: bool) -> i32 {
    use std::io::BufRead;
    let (send, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut out = std::io::stdout().lock();
    session::serve(warp, lines, &mut out)
}

#[cfg(all(test, windows))]
mod tests;
