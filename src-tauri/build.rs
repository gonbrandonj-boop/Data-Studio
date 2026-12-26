use std::process::Command;

/// What `git` answers in the package's folder; nothing where there is no git or no checkout (a source archive).
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    out.status.success().then_some(said)
}

/// Names the build by the revision it is made from, for About and the log (`edition::Build`).
fn name_the_build() {
    let release = std::env::var("PROFILE").is_ok_and(|profile| profile == "release");
    let revision = git(&["rev-parse", "--short=12", "HEAD"]).filter(|r| !r.is_empty());
    let tree = match git(&["status", "--porcelain"]) {
        _ if revision.is_none() => "unknown",
        Some(changes) if changes.is_empty() => "clean",
        Some(_) => "changed",
        None => "unknown",
    };
    match git(&["rev-parse", "--git-path", "HEAD"]) {
        // A release build asks again every time (this file is never there), so that it never carries the name of
        // an older tree. A development build makes no claim about its tree, and asks again when the revision moves.
        _ if release => println!("cargo:rerun-if-changed=asked-at-every-release-build"),
        Some(head) => println!("cargo:rerun-if-changed={head}"),
        None => {}
    }
    println!(
        "cargo:rustc-env=STUDIO_BUILD_REVISION={}",
        revision.as_deref().unwrap_or("")
    );
    println!("cargo:rustc-env=STUDIO_BUILD_TREE={tree}");
    println!("cargo:rustc-env=STUDIO_BUILD_RELEASE={release}");
}

fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    name_the_build();
    tauri_build::build()
}
