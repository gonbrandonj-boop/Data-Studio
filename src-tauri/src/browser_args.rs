//! The webview's browser arguments (`app.windows[0].additionalBrowserArgs`). Setting the field replaces wry's default
//! (wry-0.58.2 `src/webview2/mod.rs:343-351`: `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`, and
//! `--autoplay-policy=no-user-gesture-required` while `autoplay` is on, `lib.rs:882`), so both are kept here, and ANGLE
//! is pinned to Direct3D 11. Arguments are compared whole: `d3d11on12` runs on Direct3D 12.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;

const DEFAULT_FEATURES: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
const AUTOPLAY: &str = "--autoplay-policy=no-user-gesture-required";

const BASE: &str = include_str!("../tauri.conf.json");

fn arguments_of(conf: &Value) -> Vec<String> {
    let args = conf["app"]["windows"][0]["additionalBrowserArgs"]
        .as_str()
        .expect("the main window sets additionalBrowserArgs");
    args.split_whitespace().map(str::to_owned).collect()
}

fn config() -> Value {
    serde_json::from_str(BASE).unwrap()
}

/// Why `args` break the Direct3D 11 rule, if they do.
fn refusal(args: &[String]) -> Option<String> {
    let angle: Vec<_> = args
        .iter()
        .filter(|a| a.starts_with("--use-angle="))
        .collect();
    if angle.len() != 1 || angle[0] != "--use-angle=d3d11" {
        return Some(format!(
            "ANGLE must be exactly --use-angle=d3d11, found {angle:?}"
        ));
    }
    for a in args {
        let low = a.to_ascii_lowercase();
        if low.starts_with("--use-gl=") || low.contains("webgpu") || low.contains("vulkan") {
            return Some(format!("{a} names another renderer"));
        }
    }
    for need in [DEFAULT_FEATURES, AUTOPLAY] {
        if !args.iter().any(|a| a == need) {
            return Some(format!("wry's default {need} was dropped"));
        }
    }
    // The whole list is pinned: an extra switch (--disable-d3d11, --enable-unsafe-swiftshader) must be a deliberate edit here.
    if args != [DEFAULT_FEATURES, AUTOPLAY, "--use-angle=d3d11"] {
        return Some(format!("the switch list is not the pinned one: {args:?}"));
    }
    None
}

fn with(angle: &str) -> Vec<String> {
    let mut v = arguments_of(&config());
    v.retain(|a| !a.starts_with("--use-angle="));
    v.push(angle.to_owned());
    v
}

#[test]
fn angle_is_pinned_to_direct3d_11_and_wrys_defaults_are_kept() {
    assert_eq!(refusal(&arguments_of(&config())), None);
}

#[test]
fn an_extra_switch_is_refused() {
    for extra in [
        "--enable-unsafe-swiftshader",
        "--disable-d3d11",
        "--disable-gpu",
    ] {
        let mut v = with("--use-angle=d3d11");
        v.push(extra.to_owned());
        assert!(refusal(&v).is_some(), "{extra}");
    }
}

#[test]
fn every_other_renderer_is_refused() {
    for other in ["d3d9", "d3d11on12", "gl", "vulkan", "swiftshader"] {
        assert!(
            refusal(&with(&format!("--use-angle={other}"))).is_some(),
            "{other}"
        );
    }
    for extra in [
        "--use-gl=angle",
        "--enable-unsafe-webgpu",
        "--use-webgpu-adapter=vulkan",
        "--use-vulkan",
    ] {
        let mut v = with("--use-angle=d3d11");
        v.push(extra.to_owned());
        assert!(refusal(&v).is_some(), "{extra}");
    }
    let mut twice = with("--use-angle=d3d11");
    twice.push("--use-angle=d3d11".to_owned());
    assert!(refusal(&twice).is_some());
    assert!(refusal(&[]).is_some(), "no ANGLE switch at all");
}

#[test]
fn a_dropped_default_switch_is_refused() {
    for gone in [DEFAULT_FEATURES, AUTOPLAY] {
        let mut v = with("--use-angle=d3d11");
        v.retain(|a| a != gone);
        assert!(refusal(&v).is_some(), "{gone}");
    }
}
