//! `--test-gizmos`: the 3D view's own arithmetic, checked in the program's own page.
//!
//! The view's cameras, the handles of a place, choosing by a rectangle or a line, and where a pointer's ray meets a
//! model or the ground are worked out in the page (TypeScript: `src/features/legacy/gizmo3d.ts`, `viewFrom.ts`,
//! `servermap/cameraViews.ts`, `modelPick.ts`, `tools/selection.ts`), not in this crate. So this start opens the page
//! the program was built with in a window that is never shown, at the address of its self-test
//! (`src/features/selftest/run.ts`), waits for the one report the page sends, prints it, and ends: 0 when every check
//! held, 1 when one did not, when the page ran none, or when no report came in time. The studio itself is not started
//! in that window, no file is opened, and the browser's profile is a folder of its own in the temporary folder, so a
//! studio that is running is not touched.
//!
//! A debug build reads its page from the page server (`devUrl`), which has to be running; a release build carries it.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

pub const ARG: &str = "--test-gizmos";
pub const USAGE: &str = "data-studio.exe --test-gizmos";

/// The self-test's address in the page (`src/main.tsx`).
const PAGE: &str = "index.html#self-test=view";
/// How long the page has to report.
const LIMIT: Duration = Duration::from_secs(60);
/// The browser profile's folder, in the temporary folder: the same each run, so one that could not be removed is used
/// again and they do not pile up.
const PROFILE: &str = "data-studio-self-test";

/// What the page reported, once.
#[derive(Clone, Default)]
struct Told(Arc<Mutex<Option<Value>>>);

impl Told {
    /// Keeps the first report; a later one changes nothing.
    fn keep(&self, report: Value) {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        slot.get_or_insert(report);
    }

    fn take(&self) -> Option<Value> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// The page's one report: kept, and the program ends.
#[tauri::command]
fn self_test_report(app: tauri::AppHandle, told: tauri::State<'_, Told>, report: Value) {
    told.keep(report);
    app.exit(0);
}

/// What a start with `args` prints, and whether a check failed; `None` when it is not this one.
pub fn run(args: &[OsString]) -> Option<Result<(String, bool), String>> {
    if args.first()?.to_str()? != ARG {
        return None;
    }
    if args.len() != 1 {
        return Some(Err(format!("usage: {USAGE}")));
    }
    let profile = std::env::temp_dir().join(PROFILE);
    let (report, failed) = match in_the_page(&profile) {
        Ok(Some(report)) => judged(&report),
        Ok(None) => (refused(&not_told()), true),
        Err(why) => (refused(&format!("the page was not opened: {why}")), true),
    };
    let report = with_note(report, left_behind(&profile));
    Some(
        serde_json::to_string_pretty(&report)
            .map(|text| (text, failed))
            .map_err(|e| e.to_string()),
    )
}

/// The page opened in a window that is not shown, until it reports or `LIMIT` passes: its report, if one came.
fn in_the_page(profile: &Path) -> Result<Option<Value>, String> {
    let told = Told::default();
    let mut context = crate::context();
    // Not the studio's window: one of this start's own, never shown. It takes the studio's window's name, so the
    // page is allowed there what it is allowed in the studio and no more.
    context.config_mut().app.windows.clear();
    let profile = profile.to_path_buf();
    let app = tauri::Builder::default()
        .manage(told.clone())
        .invoke_handler(tauri::generate_handler![self_test_report])
        .setup(move |app| {
            tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::App(PAGE.into()))
                .visible(false)
                .data_directory(profile)
                .build()?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(LIMIT);
                handle.exit(0);
            });
            Ok(())
        })
        .build(context)
        .map_err(|e| e.to_string())?;
    app.run_return(|_, _| {});
    Ok(told.take())
}

fn not_told() -> String {
    let dev = if tauri::is_dev() {
        " (this is a debug build: it reads its page from the page server, which has to be running)"
    } else {
        ""
    };
    format!(
        "the page did not report within {} seconds{dev}",
        LIMIT.as_secs()
    )
}

fn refused(why: &str) -> Value {
    json!({ "refused": why })
}

/// The groups of the view's checks, in their order (src/features/selftest/viewChecks.ts `GROUPS`): a report with
/// fewer, or with others, is not the view's.
const GROUPS: [&str; 5] = [
    "perspective",
    "orthographic",
    "handles",
    "selection",
    "surface picking",
];

/// The report the start prints for what the page sent, and whether it fails the start. A report holds: it has the
/// view's groups, every group made a check, no check failed, and the totals are the groups' sums. Anything else fails
/// it, in words.
pub(crate) fn judged(report: &Value) -> (Value, bool) {
    if let Some(why) = report.get("refused").and_then(Value::as_str) {
        return (refused(why), true);
    }
    let shaped = || -> Option<(u64, u64, u64, u64, bool)> {
        let groups = report.get("groups")?.as_array()?;
        let (mut checks, mut failed, mut idle) = (0, 0, groups.is_empty());
        for group in groups {
            group.get("name")?.as_str()?;
            let made = group.get("checks")?.as_u64()?;
            let words = group.get("failed")?.as_array()?;
            if !words.iter().all(Value::is_string) {
                return None;
            }
            checks += made;
            failed += words.len() as u64;
            idle |= made == 0;
        }
        let said = (
            report.get("checks")?.as_u64()?,
            report.get("failed")?.as_u64()?,
        );
        Some((said.0, said.1, checks, failed, idle))
    };
    let Some((said_checks, said_failed, checks, failed, idle)) = shaped() else {
        let out =
            json!({ "refused": "what the page sent is not a self-test's report", "sent": report });
        return (out, true);
    };
    if (said_checks, said_failed) != (checks, failed) {
        let why = format!(
            "the page's totals ({said_checks} checks, {said_failed} failed) are not its groups' ({checks}, {failed})"
        );
        return (json!({ "refused": why, "sent": report }), true);
    }
    let names: Vec<&str> = (report["groups"].as_array().into_iter().flatten())
        .filter_map(|group| group["name"].as_str())
        .collect();
    if names != GROUPS {
        let why = format!(
            "the page's groups ({}) are not the view's ({})",
            names.join(", "),
            GROUPS.join(", ")
        );
        return (json!({ "refused": why, "sent": report }), true);
    }
    let mut out = report.clone();
    if idle {
        out["refused"] = "a group of checks made no check".into();
    }
    out["ran in"] = "the program's own page, in a window that is not shown".into();
    (out, idle || failed > 0)
}

/// The profile's folder removed; the words of a note when it could not be. Measured on WebView2 159: the browser this
/// process started holds the folder until the process ends (it could be removed 0.4 s after), so where a page was
/// opened the folder stays, about 11 MB, and the next start uses it again.
fn left_behind(profile: &Path) -> Option<String> {
    let mut why = None;
    for _ in 0..3 {
        match std::fs::remove_dir_all(profile) {
            Ok(()) => return None,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => why = Some(e),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    why.map(|e| {
        format!(
            "the browser profile of this start stays at {} and the next start uses it again: the browser holds it \
             until the program ends ({e})",
            profile.display()
        )
    })
}

fn with_note(mut report: Value, note: Option<String>) -> Value {
    if let (Some(note), Some(map)) = (note, report.as_object_mut()) {
        map.insert("note".to_owned(), note.into());
    }
    report
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn report(groups: Value, checks: u64, failed: u64) -> Value {
        json!({ "checks": checks, "failed": failed, "groups": groups, "page": "a browser" })
    }

    #[test]
    fn a_report_whose_checks_all_held_passes_and_one_failed_check_fails_it() {
        let held = report(groups([3, 2, 1, 1, 1], &[]), 8, 0);
        let (out, failed) = judged(&held);
        assert!(!failed, "{out}");
        assert_eq!((&out["checks"], &out["failed"]), (&json!(8), &json!(0)));
        assert_eq!(out["groups"][1]["name"], "orthographic");
        assert_eq!(out["page"], "a browser");
        assert!(out.get("refused").is_none());

        let one = report(groups([3, 2, 1, 1, 1], &["x is not y"]), 8, 1);
        let (out, failed) = judged(&one);
        assert!(failed);
        assert_eq!(out["groups"][0]["failed"][0], "x is not y");
    }

    /// The view's five groups with these many checks each, the first with these failed ones.
    fn groups(checks: [u64; 5], failed: &[&str]) -> Value {
        let all = GROUPS.iter().zip(checks).enumerate().map(|(i, (name, n))| {
            json!({ "name": name, "checks": n, "failed": if i == 0 { failed } else { &[] } })
        });
        all.collect()
    }

    #[test]
    fn a_report_without_the_views_groups_fails_though_it_adds_up() {
        // One group of another name, and four of the five: checks that were never asked cannot pass.
        let other = report(json!([{ "name": "a", "checks": 3, "failed": [] }]), 3, 0);
        let (out, failed) = judged(&other);
        assert!(failed, "{out}");
        let why = out["refused"].as_str().unwrap();
        assert!(
            why.starts_with("the page's groups (a) are not the view's (perspective, "),
            "{why}"
        );
        let mut four = groups([1, 1, 1, 1, 1], &[]);
        four.as_array_mut().unwrap().pop();
        let (out, failed) = judged(&report(four, 4, 0));
        assert!(failed && out["refused"].is_string(), "{out}");
    }

    #[test]
    fn a_report_that_checked_nothing_or_does_not_add_up_or_is_none_fails_in_words() {
        // A group that made no check, and no group at all.
        let idle = report(groups([4, 0, 1, 1, 1], &[]), 7, 0);
        let (out, failed) = judged(&idle);
        assert!(
            failed && out["refused"] == "a group of checks made no check",
            "{out}"
        );
        let (out, failed) = judged(&report(json!([]), 0, 0));
        assert!(failed && out["refused"].is_string(), "{out}");
        // Totals that are not the groups' sums: a failed check cannot hide behind a zero.
        let hidden = report(groups([3, 1, 1, 1, 1], &["x"]), 7, 0);
        let (out, failed) = judged(&hidden);
        assert!(failed, "{out}");
        assert!(
            out["refused"]
                .as_str()
                .unwrap()
                .contains("are not its groups'")
        );
        assert_eq!(out["sent"]["groups"][0]["failed"][0], "x");
        // Not a report.
        for sent in [
            json!(null),
            json!("ok"),
            json!({ "checks": 1 }),
            json!({ "checks": 1, "failed": 0, "groups": [{ "name": "a" }] }),
        ] {
            let (out, failed) = judged(&sent);
            assert!(failed, "{sent}");
            assert_eq!(
                out["refused"],
                "what the page sent is not a self-test's report"
            );
        }
        // The page's own refusal, as it said it.
        let (out, failed) = judged(&json!({ "refused": "no self-test is named x" }));
        assert!(failed);
        assert_eq!(out, json!({ "refused": "no self-test is named x" }));
    }

    #[test]
    fn only_the_first_report_is_kept_and_other_starts_are_not_this_one() {
        let told = Told::default();
        told.keep(json!(1));
        told.keep(json!(2));
        assert_eq!(told.take(), Some(json!(1)));
        assert_eq!(told.take(), None);
        let args = |list: &[&str]| list.iter().map(Into::into).collect::<Vec<OsString>>();
        assert!(run(&args(&["--map-check", "a"])).is_none());
        assert!(run(&args(&[])).is_none());
        // With anything after it, it is refused before a window is made.
        assert!(run(&args(&[ARG, "more"])).unwrap().is_err());
    }

    #[test]
    fn a_profile_folder_is_removed_and_one_that_is_not_there_is_no_note() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile");
        std::fs::create_dir_all(profile.join("deep")).unwrap();
        std::fs::write(profile.join("deep").join("file"), b"x").unwrap();
        assert_eq!(left_behind(&profile), None);
        assert!(!profile.exists());
        assert_eq!(left_behind(&profile), None);
        let noted = with_note(json!({ "checks": 1 }), Some("left".to_owned()));
        assert_eq!(noted, json!({ "checks": 1, "note": "left" }));
        assert_eq!(
            with_note(json!({ "checks": 1 }), None),
            json!({ "checks": 1 })
        );
    }
}
