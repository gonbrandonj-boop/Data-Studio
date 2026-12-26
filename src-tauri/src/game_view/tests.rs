//! The game view service against a fake view tool. The fake is this test binary run again with
//! `STUDIO_GAME_VIEW_FAKE=<behaviour> <mode>` in its environment, given by `Command::env` through
//! [`crate::process::spawn_piped`]; frames reach a recording [`FrameSink`]. Every child a test starts is recorded in
//! `AppState.children` and stopped by its PID.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::BufRead;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use studio_view::{Rect, ViewError};

use super::protocol::{Answer, Event, Keys, Lighting, Look, Op, OpenArgs, Request, Season};
use super::service::{
    ANSWER, FAKE, FrameSink, GameViewState, OPEN_ANSWER, Service, ViewState, answer_limit,
};
use crate::state::AppState;

/// This test binary as the view tool, when a test started it so; nothing in a normal run. Behaviours: `answers`
/// (answers every request, echoing the line it read; ends at bye), `stale` (as `answers`, but each open first gets a
/// refusal under an older n and a frame of the revision before, then its answer and a frame of its revision), `hang`
/// (answers the open only, then nothing, ignores bye and the end of its input), `holds` (as `answers`, and holds each
/// opened old client's data.sah and data.saf as the tool does, until it opens another), `draws` (as `answers`, and its hello says
/// `world`), `refuses` (as `draws`, but refuses every open with a `world`, in the tool's words for one outside the
/// temporary folder). An open with a `world` is answered with the SHA-256 of that file as read then, refused when it is
/// not there, and refused by any other behaviour (a tool from before `world` is never sent one); an open at x 999 is refused with
/// whether its world file was there, and one at x 666 ends the tool unanswered. `actors` (as `draws`, and its
/// hello says `actors`: an `actors` list is answered at once with a frame of the shown revision, list 99 is refused, and
/// each list's `actors` event waits for the next `show`) and `noactors` (as `draws`, refusing `actors` as an unknown op);
/// both put in each answer how many `actors` lines they read ([`super::actors_tests`]). `counts` (as `answers`, and
/// around each open's first frame it says its counters: once before the frame, then after it once with every value
/// and once without those a tool may not have measured).
#[test]
fn fake_tool() {
    let Ok(fake) = std::env::var(FAKE) else {
        return;
    };
    let (behaviour, mode) = fake.split_once(' ').unwrap();
    if mode == "--about" {
        say(&json!({"build": "public", "version": 1}));
        return;
    }
    let mut hello = json!({"version": 1, "build": "public", "luid": "0x00000000000182e9",
        "adapter": "Fake", "warp": true});
    if matches!(behaviour, "draws" | "refuses" | "actors" | "noactors") {
        hello["world"] = json!(true);
    }
    if behaviour == "actors" {
        hello["actors"] = json!(true);
    }
    say(&json!({ "hello": hello }));
    let mut opened = false;
    let mut revision = 0;
    let mut held = Vec::new();
    let counts = matches!(behaviour, "actors" | "noactors");
    let (mut actors_seen, mut installing) = (0, Vec::new());
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        if behaviour == "hang" && opened {
            continue;
        }
        let request: Value = serde_json::from_str(&line).unwrap();
        let n = request["n"].as_u64().unwrap();
        let mut answer = json!({"n": n, "ok": true, "line": line});
        if request["op"] == "actors" {
            actors_seen += 1;
        }
        if counts {
            answer["actors_seen"] = json!(actors_seen);
        }
        match request["op"].as_str().unwrap() {
            "open" if request["x"] == 999 => {
                let there = request["world"]
                    .as_str()
                    .is_some_and(|w| PathBuf::from(w).is_file());
                say(&json!({"n": n, "ok": false, "error": format!("world was there: {there}")}));
                say(&json!({"frame": {"slot": 0, "seq": 2 * n, "n": n, "revision": revision}}));
                continue;
            }
            "open" if request["x"] == 666 => return,
            "open" if request["map"] == 999 => {
                // Refused: the tool stays on its map and draws it again.
                say(&json!({"n": n, "ok": false, "error": "There is no map 999"}));
                say(&json!({"frame": {"slot": 0, "seq": 2 * n, "n": n, "revision": revision}}));
                continue;
            }
            "open"
                if request.get("world").is_some()
                    && !matches!(behaviour, "draws" | "actors" | "noactors") =>
            {
                let error = if behaviour == "refuses" {
                    "world must be in the temporary folder"
                } else {
                    "a tool from before K6 was sent a world"
                };
                say(&json!({"n": n, "ok": false, "error": error}));
                continue;
            }
            "open" => {
                if let Some(world) = request["world"].as_str() {
                    let Ok(bytes) = std::fs::read(world) else {
                        say(&json!({"n": n, "ok": false, "error": "world could not be read"}));
                        continue;
                    };
                    answer["world"] = json!(hex::encode(studio_formats::crypto::sha256(&bytes)));
                }
                opened = true;
                revision = request["revision"].as_u64().unwrap();
                if behaviour == "slow" {
                    // A first load of a real map can take this long.
                    std::thread::sleep(Duration::from_secs(6));
                }
                answer["map"] = request["map"].clone();
                answer["side"] = json!(1024);
                if behaviour == "holds" {
                    let source = PathBuf::from(request["source"].as_str().unwrap());
                    // The tool lets go of the map it showed once another opens.
                    held.clear();
                    if source.is_dir() {
                        // An extracted client: the map's loose file, held while the tool reads it.
                        let map = request["map"].as_u64().unwrap();
                        held.push(hold_for_reading(
                            &source.join("world").join(format!("{map}.wld")),
                        ));
                    } else {
                        held.extend(
                            ["sah", "saf"]
                                .map(|pair| hold_for_reading(&source.with_extension(pair))),
                        );
                    }
                }
                if behaviour == "counts" {
                    let counters = |seq: u64| {
                        json!({"seq": seq, "frame_us": 812, "draw_calls": 212, "instances_drawn": 4166,
                            "instances": 13625, "triangles_drawn": 5_000_000_000u64, "textures": 500,
                            "texture_bytes": 173_254_504, "mesh_bytes": 64_602_552})
                    };
                    say(&json!({ "counters": counters(2 * n) }));
                    say(&answer);
                    say(
                        &json!({"frame": {"slot": 1, "seq": 2 * n + 1, "n": n, "revision": revision}}),
                    );
                    let mut all = counters(2 * n + 1);
                    (all["gpu_us"], all["pick_us"]) = (json!(1934), json!(41));
                    say(&json!({ "counters": all }));
                    say(&json!({ "counters": counters(2 * n + 1) }));
                    continue;
                }
                if behaviour == "stale" {
                    say(&json!({"n": n - 1, "ok": false, "error": "a stale answer was taken"}));
                    say(
                        &json!({"frame": {"slot": 0, "seq": 2 * n, "n": n - 1, "revision": revision - 1}}),
                    );
                    say(&answer);
                    say(
                        &json!({"frame": {"slot": 1, "seq": 2 * n + 1, "n": n, "revision": revision}}),
                    );
                    continue;
                }
            }
            "size" => {
                answer["pid"] = json!(std::process::id());
                answer["handles"] = json!([11, 22]);
            }
            "actors" if behaviour != "actors" => {
                say(&json!({"n": n, "ok": false, "error": "unknown op actors"}));
                continue;
            }
            "actors" if request["list"] == 99 => {
                say(&json!({"n": n, "ok": false, "error": "actor 1: key 7 is already actor 0's"}));
                continue;
            }
            "actors" => {
                let list = request["list"].clone();
                answer["list"] = list.clone();
                say(&answer);
                say(&json!({"frame": {"slot": 0, "seq": 2 * n, "n": n, "revision": revision}}));
                let drawn = request["actors"].as_array().unwrap().len();
                installing.push(
                    json!({"actors": {"list": list, "drawn": drawn, "skipped": 0,
                    "why": [], "looks": [{"id": 5, "name": "Wolf", "level": 3}]}}),
                );
                continue;
            }
            "show" => {
                say(&answer);
                installing.drain(..).for_each(|done| say(&done));
                continue;
            }
            "bye" => {
                say(&answer);
                return;
            }
            _ => {}
        }
        say(&answer);
    }
    if behaviour == "hang" {
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
}

fn say(line: &Value) {
    println!("{line}");
}

/// `path` opened as the tool opens an old client's data.sah and data.saf for as long as it shows its map:
/// read only, shared for reading only.
fn hold_for_reading(path: &std::path::Path) -> std::fs::File {
    studio_formats::share::open(
        std::fs::OpenOptions::new().read(true),
        path,
        studio_formats::share::Hold::Reader,
    )
    .unwrap()
}

/// What the service asked of the picture, in order.
#[derive(Clone, Default)]
pub(super) struct Recorder(Arc<Mutex<Vec<String>>>);

impl Recorder {
    fn note(&self, what: String) -> Result<(), ViewError> {
        self.0.lock().unwrap().push(what);
        Ok(())
    }
    pub(super) fn seen(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl FrameSink for Recorder {
    fn show(&mut self, slot: u8) -> Result<(), ViewError> {
        self.note(format!("show {slot}"))
    }
    fn skip(&mut self, slot: u8) -> Result<(), ViewError> {
        self.note(format!("skip {slot}"))
    }
    fn open(&mut self, _child: isize, handles: [u64; 2], w: u32, h: u32) -> Result<(), ViewError> {
        self.note(format!("open {} {} {w}x{h}", handles[0], handles[1]))
    }
    fn place(&mut self, r: Rect) -> Result<(), ViewError> {
        self.note(format!("place {} {} {}x{}", r.x, r.y, r.width, r.height))
    }
    fn adapter(&mut self, luid: u64) -> Result<(), ViewError> {
        self.note(format!("adapter {luid:#x}"))
    }
}

/// The `game-view-state` events the service sent.
#[derive(Clone, Default)]
pub(super) struct Said(Arc<Mutex<Vec<GameViewState>>>);

impl Said {
    pub(super) fn all(&self) -> Vec<GameViewState> {
        self.0.lock().unwrap().clone()
    }
    fn states(&self) -> Vec<(ViewState, Option<u64>)> {
        self.all().iter().map(|s| (s.state, s.revision)).collect()
    }
}

pub(super) fn fake(behaviour: &'static str) -> (Service, Said) {
    let said = Said::default();
    let to = said.clone();
    let mut service = Service::new(Arc::new(move |state| to.0.lock().unwrap().push(state)));
    service.fake = Some(behaviour);
    (service, said)
}

pub(super) fn tool() -> PathBuf {
    std::env::current_exe().unwrap()
}

pub(super) fn args(revision: u64) -> OpenArgs {
    OpenArgs {
        source: PathBuf::from(r"C:\fake\data.sah"),
        keys: Keys::default(),
        map: 3,
        x: 0.0,
        z: 0.0,
        revision,
        world: None,
        stand_in: None,
    }
}

/// Starts the fake with a legacy client, "This PC runs the live game" on (legacy clients are never refused).
fn start(service: &Service, state: &AppState, revision: u64) -> Recorder {
    let sink = Recorder::default();
    service
        .start(state, &tool(), args(revision), Box::new(sink.clone()))
        .unwrap();
    sink
}

pub(super) fn pids(state: &AppState) -> Vec<u32> {
    state.children().values().copied().collect()
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn line_of(answer: &Answer) -> &str {
    answer.fields["line"].as_str().unwrap()
}

#[test]
fn vectors_round_trip() {
    for line in [
        r#"{"n":3,"op":"camera","eye":[1,2,-3],"target":[1,2,7]}"#,
        r#"{"n":4,"op":"look","lighting":"modern","minute":1110,"season":"active","snow":false,"as_players":false}"#,
        r#"{"n":5,"op":"size","width":0,"height":600}"#,
        r#"{"n":6,"op":"look","lighting":"modern","minute":1440,"season":"none","snow":false,"as_players":false}"#,
    ] {
        let request: Request = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&request).unwrap(), line);
    }
    let camera: Request =
        serde_json::from_str(r#"{"n":3,"op":"camera","eye":[1,2,-3],"target":[1,2,7]}"#).unwrap();
    assert_eq!(
        camera,
        Request {
            n: 3,
            op: Op::Camera {
                eye: [1.0, 2.0, -3.0],
                target: [1.0, 2.0, 7.0]
            }
        }
    );
    for line in [
        r#"{"n":5,"ok":false,"error":"width must be 1 to 8192"}"#,
        r#"{"n":6,"ok":false,"error":"minute must be 0 to 1439"}"#,
        r#"{"n":7,"ok":false,"error":"unknown op fly"}"#,
        r#"{"n":0,"ok":false,"error":"not a request"}"#,
    ] {
        let answer: Answer = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&answer).unwrap(), line);
    }
    // The studio never sends these: they are no request of its own.
    for line in [r#"{"n":7,"op":"fly"}"#, "not json"] {
        assert!(serde_json::from_str::<Request>(line).is_err(), "{line}");
    }
    // The tool's events as the tool prints them (Hello, FrameEvent).
    let hello = r#"{"hello":{"version":1,"build":"public","luid":"0x00000000000182e9","adapter":"Microsoft Basic Render Driver","warp":true}}"#;
    let frame = r#"{"frame":{"slot":1,"seq":7,"n":3,"revision":9}}"#;
    for line in [hello, frame] {
        let event: Event = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
    }
    let Event::Hello(hello) = serde_json::from_str(hello).unwrap() else {
        panic!("not a hello");
    };
    assert_eq!(hello.luid(), Some(0x182e9));
}

#[test]
fn a_request_gets_its_answer() {
    let state = AppState::default();
    let (service, _) = fake("answers");
    let sink = start(&service, &state, 5);
    let answer = service
        .request(Op::Camera {
            eye: [1.0, 2.0, -3.0],
            target: [1.0, 2.0, 7.0],
        })
        .unwrap();
    assert_eq!((answer.n, answer.ok), (2, true), "the open was 1");
    assert_eq!(
        line_of(&answer),
        r#"{"n":2,"op":"camera","eye":[1,2,-3],"target":[1,2,7]}"#
    );
    // The box is placed before frames open; the same size again asks the tool nothing.
    let rect = |x| Rect {
        x,
        y: 20,
        width: 64,
        height: 48,
    };
    service.place(rect(10)).unwrap();
    service.place(rect(-12)).unwrap();
    assert_eq!(
        sink.seen(),
        [
            "adapter 0x182e9",
            "place 10 20 64x48",
            "open 11 22 64x48",
            "place -12 20 64x48"
        ]
    );
    assert_eq!(service.request(Op::Show { on: true }).unwrap().n, 4);
    service.stop();
    assert!(
        service.request(Op::Show { on: true }).is_err(),
        "nothing runs"
    );
}

/// (on any path): the page's numbers are f64, and a finite one past f32::MAX becomes an infinite f32 in a
/// command's arguments, which JSON would carry to the tool as `null`. Such a camera or start point, or a NaN, is refused
/// in words and never sent.
#[test]
fn a_camera_out_of_the_f32_range_is_never_sent() {
    const WORDS: &str =
        "The camera is out of the range the game takes: press From above, then Start again.";
    // As a command reads the page's numbers: the call's body is read as a JSON value first (tauri 2.13.0
    // ipc/protocol.rs:526) and the argument is taken from that value (ipc/command.rs:109), so the number is an f64
    // made an f32. (Read straight from text as an f32, serde_json with `float_roundtrip` refuses the number itself.)
    let page: serde_json::Value = serde_json::from_str("[1, 3.41e38, 2]").unwrap();
    let past: [f32; 3] = serde_json::from_value(page).unwrap();
    assert_eq!(past, [1.0, f32::INFINITY, 2.0]);
    assert!(serde_json::from_str::<[f32; 3]>("[1, 3.41e38, 2]").is_err());
    let state = AppState::default();
    let (service, _) = fake("answers");
    let _sink = start(&service, &state, 5);
    let nan = [0.0, f32::NAN, 0.0];
    for (eye, target) in [(past, [0.0; 3]), ([0.0; 3], past), (nan, [0.0; 3])] {
        let e = service.request(Op::Camera { eye, target }).unwrap_err();
        assert_eq!(
            (e.code, e.message.as_str()),
            ("refused", WORDS),
            "{eye:?} {target:?}"
        );
    }
    for (x, z) in [(f32::NAN, 0.0), (0.0, past[1])] {
        let sink = Box::new(Recorder::default());
        let start = service.start(&state, &tool(), OpenArgs { x, z, ..args(6) }, sink);
        let e = start.unwrap_err();
        assert_eq!((e.code, e.message.as_str()), ("refused", WORDS), "{x} {z}");
    }
    assert_eq!(
        line_of(&service.request(Op::Pick { x: 3, y: 4 }).unwrap()),
        r#"{"n":2,"op":"pick","x":3,"y":4}"#,
        "none was sent, and the tool still runs"
    );
    service.stop();
}

/// An answer under an n not awaited reaches no request; a frame of an older revision is
/// skipped (its slot goes back to the tool), never shown.
#[test]
fn stale_answers_and_frames_are_ignored() {
    let state = AppState::default();
    let (service, said) = fake("stale");
    let sink = start(&service, &state, 5);
    until("the first frame of revision 5", || sink.seen().len() == 3);
    let answer = service.request(Op::Open(args(6))).unwrap();
    assert_eq!(
        (answer.n, answer.ok),
        (2, true),
        "the refusal under n 1 was dropped"
    );
    until("the first frame of revision 6", || sink.seen().len() == 5);
    assert_eq!(
        sink.seen(),
        ["adapter 0x182e9", "skip 0", "show 1", "skip 0", "show 1"]
    );
    assert_eq!(
        said.states(),
        [
            (ViewState::Starting, Some(5)),
            (ViewState::Ready, Some(5)),
            (ViewState::Updating, Some(6)),
            (ViewState::Ready, Some(6)),
        ]
    );
    service.stop();
}

/// A refused `open` leaves the tool on the map it shows: its frames are shown again, not skipped as stale.
#[test]
fn a_refused_open_keeps_the_map_shown() {
    let state = AppState::default();
    let (service, said) = fake("stale");
    let sink = start(&service, &state, 5);
    until("the first frame of revision 5", || sink.seen().len() == 3);
    let mut open = args(6);
    open.map = 999;
    let refused = service.request(Op::Open(open)).unwrap_err();
    assert_eq!(
        (refused.code, refused.message.as_str()),
        ("refused", "There is no map 999")
    );
    until("the map's next frame", || sink.seen().len() == 4);
    assert_eq!(
        sink.seen(),
        ["adapter 0x182e9", "skip 0", "show 1", "show 0"]
    );
    assert_eq!(
        said.states(),
        [
            (ViewState::Starting, Some(5)),
            (ViewState::Ready, Some(5)),
            (ViewState::Updating, Some(6)),
        ]
    );
    service.stop();
}

#[test]
fn about_names_the_tools_build() {
    let state = AppState::default();
    let (service, _) = fake("answers");
    assert_eq!(service.about(&state, &tool()).as_deref(), Some("public"));
    assert!(pids(&state).is_empty());
}

/// The studio's own sink: the compositor is made on its own thread, for a window of another thread, and only once
/// the adapter is told; a dropped sink lets go of the window before the drop returns, so the next tool's picture can
/// be made on it at once.
#[cfg(windows)]
#[test]
fn a_dropped_sink_frees_the_window() {
    use super::CompositorSink;
    let window = studio_view::TestWindow::new().unwrap();
    let luid = studio_view::warp_luid().unwrap();
    let mut first = CompositorSink::new(window.hwnd());
    assert_eq!(
        first.show(0),
        Err(ViewError::NotOpen),
        "nothing before the adapter"
    );
    first.adapter(luid).unwrap();
    let rect = Rect {
        x: 4,
        y: 8,
        width: 64,
        height: 48,
    };
    first.place(rect).unwrap();
    assert_eq!(first.skip(0), Err(ViewError::NotOpen), "no frames yet");
    let mut second = CompositorSink::new(window.hwnd());
    assert!(second.adapter(luid).is_err(), "one picture per window");
    drop(first);
    second.adapter(luid).unwrap();
    second.place(rect).unwrap();
}

/// `open` waits 30 s (a first load of a real map can be slow), and `look`, which can load an old client's map
/// again; every other request 5 s.
#[test]
fn open_and_look_wait_longer_than_other_requests() {
    assert_eq!(OPEN_ANSWER, Duration::from_secs(30));
    assert_eq!(ANSWER, Duration::from_secs(5));
    assert_eq!(answer_limit(&Op::Open(args(1))), OPEN_ANSWER);
    let look = Op::Look(Look {
        lighting: Lighting::Original,
        minute: None,
        season: Season::None,
        snow: false,
        as_players: false,
    });
    assert_eq!(answer_limit(&look), OPEN_ANSWER);
    let others = [
        Op::Size {
            width: 1,
            height: 1,
        },
        Op::Camera {
            eye: [0.0; 3],
            target: [0.0; 3],
        },
        Op::Show { on: true },
        Op::Pick { x: 0, y: 0 },
        Op::Save {
            path: PathBuf::from(r"C:\fake\view.png"),
        },
        Op::Bye,
    ];
    for op in &others {
        assert_eq!(answer_limit(op), ANSWER, "{op:?}");
    }
}

#[test]
fn a_slow_open_is_waited_for() {
    let state = AppState::default();
    let (service, said) = fake("slow");
    let began = Instant::now();
    let _sink = start(&service, &state, 5);
    let took = began.elapsed();
    assert!(
        took >= Duration::from_secs(6) && took < OPEN_ANSWER,
        "{took:?}"
    );
    assert_eq!(pids(&state).len(), 1, "still running");
    assert_eq!(said.states(), [(ViewState::Starting, Some(5))]);
    service.stop();
}

/// The view tool is the studio's own exe: no path to set, nothing to bundle beside it.
#[test]
fn the_tool_is_this_exe() {
    assert_eq!(
        super::tool_path().unwrap(),
        std::env::current_exe().unwrap()
    );
    assert_eq!(super::WORLD_VIEW_ARG, "--world-view");
}

/// A tool that ends by itself (here killed by its PID, as an earlier build killed it) is marked in the Output panel,
/// the studio's log, as well as said to the page; a stop the studio asked for is logged as such.
#[test]
fn a_stop_is_marked_in_the_output() {
    let (pids_seen, log) = crate::logging::captured(|| {
        let state = AppState::default();
        let (service, said) = fake("answers");
        let _sink = start(&service, &state, 5);
        let killed = pids(&state)[0];
        crate::process::kill_tree(killed);
        until("stopped is said", || {
            said.all()
                .last()
                .is_some_and(|s| s.state == ViewState::Stopped)
        });
        let _sink = start(&service, &state, 6);
        let stopped = pids(&state)[0];
        service.stop();
        (killed, stopped)
    });
    let (killed, stopped) = pids_seen;
    assert!(
        log.lines().any(|l| l.contains("WARN")
            && l.contains(&format!(
                "the view tool (pid {killed}) stopped: The view tool stopped"
            ))),
        "{log}"
    );
    assert!(
        log.lines().any(|l| l.contains("INFO")
            && l.contains(&format!("the view tool (pid {stopped}) was stopped"))),
        "{log}"
    );
}

/// The tool's refusal names its own step only ("the picture could not be saved: Open the PNG output
/// file"). The page's words name the OS's reason, found by opening the path
/// as the tool does, for writing, without changing what is there; else the tool's step, without its own "could not be
/// saved" (the page says "not saved" once).
#[test]
#[allow(clippy::permissions_set_readonly_false)] // the test's own file, made writable again to be cleaned up
fn a_picture_not_saved_names_the_os_reason() {
    const WORDS: &str = "the picture could not be saved: Open the PNG output file";
    let os = |code| std::io::Error::from_raw_os_error(code).to_string();
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked.png");
    std::fs::write(&locked, b"old").unwrap();
    let mut read_only = std::fs::metadata(&locked).unwrap().permissions();
    read_only.set_readonly(true);
    std::fs::set_permissions(&locked, read_only.clone()).unwrap();
    let denied = if cfg!(windows) { 5 } else { 13 };
    assert_eq!(
        super::not_saved_why(&locked, WORDS),
        os(denied),
        "access denied"
    );
    assert_eq!(std::fs::read(&locked).unwrap(), b"old");
    read_only.set_readonly(false);
    std::fs::set_permissions(&locked, read_only).unwrap();
    let nowhere = dir.path().join("gone").join("map.png");
    assert_eq!(
        super::not_saved_why(&nowhere, WORDS),
        os(if cfg!(windows) { 3 } else { 2 }),
        "no such folder"
    );
    let new = dir.path().join("new.png");
    assert_eq!(
        super::not_saved_why(&new, WORDS),
        "Open the PNG output file"
    );
    assert!(!new.exists(), "nothing is left behind");
    std::fs::write(&new, b"kept").unwrap();
    assert_eq!(
        super::not_saved_why(&new, WORDS),
        "Open the PNG output file"
    );
    assert_eq!(std::fs::read(&new).unwrap(), b"kept");
}

/// The empty file the probe made, when it cannot be deleted (an indexer holds it, the folder lets files be
/// made but not deleted), is named in the words; a file that was there before is never deleted.
#[test]
fn a_probe_file_that_cannot_be_deleted_is_named() {
    const WORDS: &str = "the picture could not be saved: Open the PNG output file";
    let held = || {
        Err(std::io::Error::from_raw_os_error(
            studio_formats::error::IN_USE[0],
        ))
    };
    let dir = tempfile::tempdir().unwrap();
    let new = dir.path().join("new.png");
    assert_eq!(
        super::probe(&new, WORDS, |_| held()),
        format!(
            "Open the PNG output file. The empty file the studio made at that path to find out why could not be \
             deleted ({}): delete it",
            std::io::Error::from_raw_os_error(studio_formats::error::IN_USE[0])
        )
    );
    assert_eq!(
        std::fs::read(&new).unwrap(),
        b"",
        "the file named is the empty one made"
    );
    let asked = std::cell::Cell::new(false);
    assert_eq!(
        super::probe(&new, WORDS, |_| {
            asked.set(true);
            held()
        }),
        "Open the PNG output file",
        "a file there before is opened as it is"
    );
    assert!(!asked.get(), "and never deleted");
}

/// A path is shown plain: Windows' verbatim `\\?\` prefix is left out.
#[test]
fn shown_path_has_no_verbatim_prefix() {
    use super::plain_path;
    let plain = |s: &str| plain_path(&PathBuf::from(s)).to_string_lossy().into_owned();
    assert_eq!(
        plain(r"\\?\C:\app\data-studio.exe"),
        r"C:\app\data-studio.exe"
    );
    assert_eq!(
        plain(r"\\?\UNC\host\share\tool.exe"),
        r"\\host\share\tool.exe"
    );
    assert_eq!(plain(r"C:\app\tool.exe"), r"C:\app\tool.exe");
    assert_eq!(plain(r"\\host\share\tool.exe"), r"\\host\share\tool.exe");
    let info = super::GameViewInfo {
        build: None,
        luid: None,
        adapter: None,
        warp: None,
        draws_edits: false,
        draws_actors: false,
        edits_refused: None,
    };
    let sent = serde_json::to_value(&info).unwrap();
    assert!(sent.get("toolPath").is_none() && sent.get("bundled").is_none());
    // The names the old-client page reads (api.ts).
    assert_eq!(sent["drawsEdits"], false);
    assert!(sent["editsRefused"].is_null());
    let file = super::FileView {
        map: 3,
        note: None,
        drawn: Some("d".into()),
    };
    let sent = serde_json::to_value(&file).unwrap();
    assert_eq!((&sent["note"], &sent["drawn"]), (&Value::Null, &json!("d")));
}

/// A start right after the tool died, while Windows still calls its process alive, starts a new one.
#[test]
fn a_tool_that_said_stopped_is_not_asked_again() {
    let state = AppState::default();
    let (service, _) = fake("answers");
    let _sink = start(&service, &state, 1);
    let first = pids(&state);
    (super::service::lock(&service.running)
        .as_ref()
        .unwrap()
        .link)
        .stop(Some("died"));
    let _sink = start(&service, &state, 2);
    let second = pids(&state);
    assert!(second.len() == 1 && second != first, "{first:?} {second:?}");
    service.stop();
}

/// The tool's counters line reads with and without the values a tool may not have measured, and no other line is
/// taken for one.
#[test]
fn a_counters_line_reads_and_what_it_leaves_out_stays_out() {
    let line = r#"{"counters":{"seq":7,"frame_us":812,"gpu_us":1934,"draw_calls":212,"instances_drawn":4166,"instances":13625,"triangles_drawn":5000000000,"textures":96,"texture_bytes":6000000000,"mesh_bytes":7000000000,"pick_us":41}}"#;
    let Event::Counters(all) = serde_json::from_str::<Event>(line).unwrap() else {
        panic!("not a counters line");
    };
    assert_eq!(
        (all.seq, all.frame_us, all.gpu_us, all.pick_us),
        (7, 812, Some(1934), Some(41))
    );
    assert_eq!(
        (all.triangles_drawn, all.texture_bytes, all.mesh_bytes),
        (5_000_000_000, 6_000_000_000, 7_000_000_000)
    );
    // Written again it is the tool's own line.
    assert_eq!(serde_json::to_string(&Event::Counters(all)).unwrap(), line);
    let line = r#"{"counters":{"seq":7,"frame_us":812,"draw_calls":212,"instances_drawn":4166,"instances":13625,"triangles_drawn":8,"textures":1,"texture_bytes":84,"mesh_bytes":312}}"#;
    let Event::Counters(some) = serde_json::from_str::<Event>(line).unwrap() else {
        panic!("not a counters line");
    };
    assert_eq!((some.gpu_us, some.pick_us), (None, None));
    assert_eq!(serde_json::to_string(&Event::Counters(some)).unwrap(), line);
    // A measured 0 is a measurement, and stays.
    let zero = line.replace(r#""frame_us":812,"#, r#""frame_us":812,"gpu_us":0,"#);
    let Event::Counters(zero) = serde_json::from_str::<Event>(&zero).unwrap() else {
        panic!("not a counters line");
    };
    assert_eq!((zero.gpu_us, zero.pick_us), (Some(0), None));
    // One that lacks a counter every tool measures is no counters line, and so no event at all.
    let short = line.replace(r#""draw_calls":212,"#, "");
    assert!(serde_json::from_str::<Event>(&short).is_err());
}

/// The tool's counters reach the page in a `game-view-state` event of their own, with the page's start, only once a
/// frame of the newest revision is shown; what the tool did not measure is not in the event.
#[test]
fn counters_reach_the_page_with_their_start_once_its_picture_shows() {
    let state = AppState::default();
    let (service, said) = fake("counts");
    let sink = start(&service, &state, 5);
    let counted = |said: &Said| said.all().iter().filter(|s| s.counters.is_some()).count();
    until("the counters after the first frame", || counted(&said) == 2);
    assert_eq!(sink.seen(), ["adapter 0x182e9", "show 1"]);
    // Those said before the first frame were dropped: the picture they are of was not shown.
    assert_eq!(
        said.states(),
        [
            (ViewState::Starting, Some(5)),
            (ViewState::Ready, Some(5)),
            (ViewState::Ready, None),
            (ViewState::Ready, None),
        ]
    );
    let events: Vec<Value> = (said.all().iter())
        .map(|s| serde_json::to_value(s).unwrap())
        .collect();
    assert_eq!(events[1], json!({"state": "ready", "revision": 5}));
    assert_eq!(
        events[2],
        json!({"state": "ready", "counters": {"start": 5, "seq": 3, "frame_us": 812, "gpu_us": 1934,
            "draw_calls": 212, "instances_drawn": 4166, "instances": 13625,
            "triangles_drawn": 5_000_000_000u64, "textures": 500, "texture_bytes": 173_254_504,
            "mesh_bytes": 64_602_552, "pick_us": 41}})
    );
    assert_eq!(
        events[3],
        json!({"state": "ready", "counters": {"start": 5, "seq": 3, "frame_us": 812,
            "draw_calls": 212, "instances_drawn": 4166, "instances": 13625,
            "triangles_drawn": 5_000_000_000u64, "textures": 500, "texture_bytes": 173_254_504,
            "mesh_bytes": 64_602_552}})
    );

    // Another start over the running tool: its counters name it, and again none before its first frame.
    let again = Recorder::default();
    service
        .start(&state, &tool(), args(6), Box::new(again))
        .unwrap();
    until("the counters of the second start", || counted(&said) == 4);
    let all = said.all();
    assert_eq!(
        said.states()[4..],
        [
            (ViewState::Updating, Some(6)),
            (ViewState::Ready, Some(6)),
            (ViewState::Ready, None),
            (ViewState::Ready, None),
        ]
    );
    assert!(
        (all[6..].iter()).all(|s| s
            .counters
            .is_some_and(|c| c.start == 6 && c.counters.seq == 5)),
        "{:?}",
        &all[6..]
    );

    // A refused open leaves the tool on its map: the counters are again of the start before.
    let mut refused = args(7);
    refused.map = 999;
    let sink = Recorder::default();
    assert!(
        service
            .start(&state, &tool(), refused, Box::new(sink))
            .is_err()
    );
    service.request(Op::Open(args(8))).unwrap();
    until("the counters after the reload", || counted(&said) == 6);
    assert!(
        (said.all().iter().rev().take(2)).all(|s| s.counters.is_some_and(|c| c.start == 6)),
        "a reload is of the same start"
    );
    service.stop();
    // Once it stopped nothing more is said of it.
    assert_eq!(said.all().last().unwrap().state, ViewState::Stopped);
}
