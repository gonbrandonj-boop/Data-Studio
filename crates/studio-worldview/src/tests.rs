//! The view on WARP: its hello, its answers and refusals, a made-up tiny map opened from a folder, and its frames handed
//! to the studio's own compositor in the keyed-mutex order (tool: key 0, draw, key 1; studio: key 1, copy, key 0).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde_json::Value;
use studio_view::{Compositor, Rect, TestWindow, warp_luid};

use crate::protocol::Open;

#[path = "draw_tests.rs"]
mod draw;
#[path = "terrain_tests.rs"]
mod terrain;

/// Writes whole lines into a channel.
struct Lines(Sender<String>, Vec<u8>);

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.1.extend_from_slice(bytes);
        while let Some(end) = self.1.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.1.drain(..=end).collect();
            let _ = self.0.send(String::from_utf8(line).unwrap());
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The view serving on its own thread on WARP, as `--warp` runs it.
struct View {
    send: Sender<String>,
    out: Receiver<String>,
    code: Receiver<i32>,
    /// The counters lines that came between the lines asked for, oldest first.
    counters: std::cell::RefCell<Vec<Value>>,
}

impl View {
    fn start() -> Self {
        let (send, lines) = channel();
        let (to_out, out) = channel();
        let (to_code, code) = channel();
        std::thread::spawn(move || {
            let code = crate::session::serve(true, lines, &mut Lines(to_out, Vec::new()));
            let _ = to_code.send(code);
        });
        Self {
            send,
            out,
            code,
            counters: std::cell::RefCell::default(),
        }
    }

    /// The next line, parsed; every line ends in `\n` alone. A counters line is not an answer, a frame or an event:
    /// it is kept in `counters` and the line after it is the next.
    fn next(&self, wait: Duration) -> Option<Value> {
        let until = std::time::Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(std::time::Instant::now());
            let line = self.out.recv_timeout(left).ok()?;
            assert!(line.ends_with('\n') && !line.contains('\r'), "{line:?}");
            let value: Value = serde_json::from_str(&line).unwrap();
            match value.get("counters") {
                Some(counters) => self.counters.borrow_mut().push(counters.clone()),
                None => return Some(value),
            }
        }
    }

    fn line(&self) -> Value {
        self.next(Duration::from_secs(30))
            .expect("a line from the view")
    }

    fn ask(&self, line: &str) -> Value {
        self.send.send(line.to_owned()).unwrap();
        self.line()
    }
}

/// The 256-byte name fields and plain numbers of a `.wld`.
#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    fn u(&mut self, v: u32) -> &mut Self {
        self.raw(&v.to_le_bytes())
    }
    fn f(&mut self, v: &[f32]) -> &mut Self {
        v.iter()
            .for_each(|x| self.0.extend_from_slice(&x.to_le_bytes()));
        self
    }
    fn name(&mut self, t: &[u8]) -> &mut Self {
        let mut field = [0u8; 256];
        field[..t.len()].copy_from_slice(t);
        self.raw(&field)
    }
    fn zeros(&mut self, n: usize) -> &mut Self {
        self.raw(&vec![0; n])
    }
}

/// A field of extent 4 (3 samples a side, all at y 0), one material slot `grass.tga` tiled every 8 units, and a house
/// placed at (2, 0, 2); every environment list empty. Laid out as the workspace's `.wld` reader reads it.
fn tiny_world() -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"FLD\0").u(4);
    (0..9).for_each(|_| {
        w.raw(&10_000u16.to_le_bytes());
    });
    w.zeros(9);
    w.u(1).name(b"grass.tga").f(&[8.0]).name(b"");
    w.name(b"");
    // Placement lists: the first names the house and places it once.
    w.u(1).name(b"house.smod").u(1).u(0);
    w.f(&[2.0, 0.0, 2.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]);
    (1..7).for_each(|_| {
        w.u(0).u(0);
    });
    // MANI names and rows, the effect file and rows, 12 bytes Episodes 4 to 6 pass, objects, sounds, music zones,
    // sound zones, ambient sounds, portals, spawn records, named boxes and NPCs: all empty.
    w.u(0).u(0).name(b"").u(0).zeros(12);
    w.u(0)
        .u(0)
        .u(0)
        .u(0)
        .u(0)
        .u(0)
        .u(0)
        .u(0)
        .u(0)
        .u(0)
        .u(0)
        .u(0);
    w.name(b"").name(b"").name(b"");
    w.f(&[0.5; 9]).f(&[100.0, 400.0]);
    w.0
}

/// A folder holding the tiny map as `world\1.wld` and its terrain texture.
fn tiny_client() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("world")).unwrap();
    std::fs::write(dir.path().join("world").join("1.wld"), tiny_world()).unwrap();
    let detail = dir.path().join("Terrain").join("detail");
    std::fs::create_dir_all(&detail).unwrap();
    let green = image::RgbaImage::from_pixel(4, 4, image::Rgba([40, 160, 40, 255]));
    green
        .save_with_format(detail.join("grass.png"), image::ImageFormat::Png)
        .unwrap();
    std::fs::rename(detail.join("grass.png"), detail.join("grass.dds")).unwrap();
    dir
}

fn open_line(n: u32, source: &Path, revision: u64) -> String {
    let source = Value::from(source.to_str().unwrap());
    format!(
        r#"{{"n":{n},"op":"open","source":{source},"keys":{{"pack":null,"content":null}},"map":1,"x":2,"z":2,"revision":{revision}}}"#
    )
}

#[test]
fn the_tiny_map_reads_with_its_terrain_texture_and_counts_what_it_skips() {
    let client = tiny_client();
    let (scene, _) = crate::scene::load(&Open {
        source: client.path().to_path_buf(),
        map: 1,
        x: 2.0,
        z: 2.0,
        revision: 1,
        world: None,
    })
    .unwrap();
    assert_eq!((scene.map, scene.side), (1, 4));
    let terrain = scene.terrain.as_ref().unwrap();
    assert_eq!((terrain.side, terrain.vertices.len()), (3, 9));
    assert_eq!(terrain.parts.len(), 1);
    assert_eq!(terrain.parts[0].texture, Some(0));
    assert_eq!(terrain.parts[0].indices.len(), 4 * 6);
    assert_eq!((scene.textures[0].width, scene.textures[0].height), (4, 4));
    assert!((scene.ground(1.0, 1.0) - 0.0).abs() < 1e-3);
    // The house is not in the folder: skipped and counted, nothing to pick.
    assert_eq!((scene.skipped_models, scene.skipped_textures), (1, 0));
    assert!(scene.models.is_empty() && scene.picks.is_empty());
    assert_eq!(scene.fog, [100.0, 400.0]);
}

/// The tiny map naming the water layout `name`.
fn tiny_world_with_water(name: &[u8]) -> Vec<u8> {
    // FLD, the extent, nine heights, nine slots, then the one layer: its count, texture, tile size and second name.
    const WATER: usize = 4 + 4 + 18 + 9 + 4 + 256 + 4 + 256;
    let mut world = tiny_world();
    world[WATER..WATER + name.len()].copy_from_slice(name);
    world
}

/// A water layout of one frame that names no texture, with the tile size `tile`.
fn tiny_layout(tile: f32) -> Vec<u8> {
    let mut w = W::default();
    w.f(&[tile]).u(0xd8ff_ffff).u(100).u(1).name(b"");
    w.0
}

/// A world file handed over (the old-client page's edits) may have the map's own water layout beside it, which the
/// client does not hold yet: that one is drawn, the client's own only when none stands there, and nothing is read
/// that is not a plain file of that folder and of a layout's size.
#[test]
fn the_maps_own_water_layout_is_read_from_beside_a_world_file_handed_over() {
    let client = tiny_client();
    let handed = tempfile::tempdir().unwrap();
    let world = handed.path().join("1.wld");
    std::fs::write(&world, tiny_world_with_water(b"1_water.wtr")).unwrap();
    let water = |world: Option<&Path>| {
        let (scene, _) = crate::scene::load(&Open {
            source: client.path().to_path_buf(),
            map: 1,
            x: 2.0,
            z: 2.0,
            revision: 1,
            world: world.map(Path::to_path_buf),
        })
        .unwrap();
        let water = scene.effects.as_ref().and_then(|e| e.water.as_ref());
        water.map(|w| (w.tile, w.to, w.frames.len()))
    };
    // Neither beside the file nor in the client: the map is drawn without water.
    assert_eq!(water(Some(&world)), None);
    // Beside the file: drawn, to three times the map's extent of 4.
    let beside = handed.path().join("1_water.wtr");
    std::fs::write(&beside, tiny_layout(48.0)).unwrap();
    assert_eq!(water(Some(&world)), Some((48.0, 12.0, 1)));
    // The client's own layout of that name gives way to the one handed over, and is drawn when none is.
    let folder = client.path().join("Entity").join("Water");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("1_water.wtr"), tiny_layout(64.0)).unwrap();
    assert_eq!(water(Some(&world)), Some((48.0, 12.0, 1)));
    std::fs::remove_file(&beside).unwrap();
    assert_eq!(water(Some(&world)), Some((64.0, 12.0, 1)));
    // A file there that is over a layout's size is not read, and one that is no layout gives way to the client's.
    std::fs::write(&beside, vec![0u8; (1 << 20) + 1]).unwrap();
    assert_eq!(water(Some(&world)), Some((64.0, 12.0, 1)));
    std::fs::write(&beside, b"no layout").unwrap();
    assert_eq!(water(Some(&world)), Some((64.0, 12.0, 1)));
    // A device's name is never opened beside the file.
    let device = handed.path().join("dev");
    std::fs::create_dir_all(&device).unwrap();
    std::fs::write(device.join("1.wld"), tiny_world_with_water(b"NUL")).unwrap();
    assert_eq!(water(Some(&device.join("1.wld"))), None);
    // A name that leads out of the folder: the map's reader refuses the file before any name is joined to a folder.
    std::fs::remove_file(&beside).unwrap();
    let inner = handed.path().join("in");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(handed.path().join("out.wtr"), tiny_layout(32.0)).unwrap();
    std::fs::write(inner.join("1.wld"), tiny_world_with_water(b"..\\out.wtr")).unwrap();
    let refused = crate::scene::load(&Open {
        source: client.path().to_path_buf(),
        map: 1,
        x: 2.0,
        z: 2.0,
        revision: 1,
        world: Some(inner.join("1.wld")),
    });
    assert!(refused.is_err_and(|why| why.contains("does not read")));
}

#[test]
fn about_answers_and_the_hello_names_the_warp_adapter() {
    assert_eq!(crate::run(&["--about".into()]), 0);
    assert_eq!(crate::run(&["--fly".into()]), 2);
    let view = View::start();
    let hello = view.line();
    let hello = &hello["hello"];
    assert_eq!(hello["version"], 1);
    assert_eq!(hello["build"], "public");
    assert_eq!(hello["warp"], true);
    assert_eq!(hello["world"], true);
    assert_eq!(hello["actors"], true);
    assert!(hello["adapter"].as_str().is_some_and(|a| !a.is_empty()));
    let luid = hello["luid"].as_str().unwrap();
    assert_eq!(luid.len(), 18);
    assert_eq!(
        u64::from_str_radix(&luid[2..], 16).unwrap(),
        warp_luid().unwrap()
    );
    assert_eq!(
        view.ask(r#"{"n":5,"op":"bye"}"#),
        serde_json::json!({"n":5,"ok":true})
    );
    assert_eq!(view.code.recv_timeout(Duration::from_secs(10)), Ok(0));
}

#[test]
fn bad_requests_are_refused_and_the_end_of_input_ends_the_view() {
    let view = View::start();
    view.line();
    let refused = |line: &str| view.ask(line);
    assert_eq!(
        refused("{"),
        serde_json::json!({"n":0,"ok":false,"error":"not a request"})
    );
    let actors = refused(r#"{"n":2,"op":"actors","list":1,"actors":[]}"#);
    assert_eq!(
        actors,
        serde_json::json!({"n":2,"ok":false,"error":"no map is open"})
    );
    let twice = r#"{"key":4,"kind":"monster","id":1,"x":0,"z":0,"facing":0}"#;
    assert_eq!(
        refused(&format!(
            r#"{{"n":7,"op":"actors","list":1,"actors":[{twice},{twice}]}}"#
        )),
        serde_json::json!({"n":7,"ok":false,"error":"actor 1: key 4 is already actor 0's"})
    );
    let missing = refused(&open_line(
        3,
        Path::new("C:\\no\\such\\client\\data.sah"),
        1,
    ));
    assert_eq!(
        (missing["n"].as_u64(), missing["ok"].as_bool()),
        (Some(3), Some(false))
    );
    assert!(missing["error"].as_str().is_some_and(|e| !e.is_empty()));
    let not_old = refused(&open_line(4, Path::new("C:\\a\\client.bin"), 1));
    assert_eq!(
        not_old["error"],
        "This view reads old clients only (data.sah, data.saf or a data folder)"
    );
    let save = refused(r#"{"n":5,"op":"save","path":"x.png"}"#);
    assert_eq!(save["error"], "no frame has been drawn yet");
    assert_eq!(
        refused(r#"{"n":6,"op":"pick","x":1,"y":1}"#),
        serde_json::json!({"n":6,"ok":true,"hit":null})
    );
    drop(view.send);
    assert_eq!(view.code.recv_timeout(Duration::from_secs(10)), Ok(0));
}

/// Frames come only once opened, sized and shown; each goes to a free slot, and none while the studio holds both.
#[test]
fn frames_go_to_free_slots_in_the_keyed_mutex_order() {
    let client = tiny_client();
    let view = View::start();
    let luid =
        u64::from_str_radix(&view.line()["hello"]["luid"].as_str().unwrap()[2..], 16).unwrap();
    let (width, height) = (64u32, 48u32);
    let sized = view.ask(&format!(
        r#"{{"n":1,"op":"size","width":{width},"height":{height}}}"#
    ));
    assert_eq!(sized["ok"], true);
    assert_eq!(sized["pid"], std::process::id());
    let handles: [u64; 2] = serde_json::from_value(sized["handles"].clone()).unwrap();
    let window = TestWindow::new().unwrap();
    let mut studio = Compositor::new(window.hwnd(), luid).unwrap();
    studio
        .place(Rect {
            x: 0,
            y: 0,
            width,
            height,
        })
        .unwrap();
    // This process is the view's: the pseudo handle of the current process stands for it.
    studio.open_frames(-1, handles, width, height).unwrap();

    let opened = view.ask(&open_line(2, client.path(), 7));
    assert_eq!(
        opened,
        // The house the tiny map places is not in the client: counted, and the map opens without it.
        serde_json::json!({"n":2,"ok":true,"map":1,"side":4,"skipped":{"models":1,"textures":0}})
    );
    let first = view.line();
    assert_eq!(
        first,
        serde_json::json!({"frame":{"slot":0,"seq":1,"n":2,"revision":7}})
    );
    studio.show(0).unwrap();
    let pixels = studio.read_back();
    assert_eq!(pixels.len(), (width * height * 4) as usize);
    let sky = &pixels[..4];
    assert!(sky[2] > sky[0] && sky[3] == 255, "{sky:?}");

    // Hidden: no frame. Shown again: a fresh one, here close above the green field.
    assert_eq!(view.ask(r#"{"n":3,"op":"show","on":false}"#)["ok"], true);
    assert_eq!(
        view.ask(r#"{"n":4,"op":"camera","eye":[2,3,-1],"target":[2,0,2]}"#)["ok"],
        true
    );
    assert_eq!(view.next(Duration::from_millis(200)), None);
    assert_eq!(view.ask(r#"{"n":5,"op":"show","on":true}"#)["ok"], true);
    assert_eq!(
        view.line()["frame"],
        serde_json::json!({"slot":1,"seq":2,"n":5,"revision":7})
    );
    studio.show(1).unwrap();
    let pixels = studio.read_back();
    let middle = &pixels[((height / 2 * width + width / 2) * 4) as usize..][..4];
    assert!(middle[1] > middle[0] && middle[1] > middle[2], "{middle:?}");

    // Neither slot taken back: two frames, then none until the studio gives one back.
    view.ask(r#"{"n":6,"op":"look","lighting":"modern","minute":1200,"season":"none","snow":true,"as_players":true}"#);
    assert_eq!(view.line()["frame"]["slot"], 0);
    view.ask(r#"{"n":7,"op":"camera","eye":[2,60,-40],"target":[2,0,2]}"#);
    assert_eq!(view.line()["frame"]["slot"], 1);
    view.ask(r#"{"n":8,"op":"camera","eye":[2,70,-40],"target":[2,0,2]}"#);
    assert_eq!(view.next(Duration::from_millis(300)), None);
    studio.show(0).unwrap();
    assert_eq!(
        view.line()["frame"],
        serde_json::json!({"slot":0,"seq":5,"n":8,"revision":7})
    );

    let png = client.path().join("frame.png");
    let save = format!(
        r#"{{"n":9,"op":"save","path":{}}}"#,
        Value::from(png.to_str().unwrap())
    );
    assert_eq!(view.ask(&save), serde_json::json!({"n":9,"ok":true}));
    let saved = image::open(&png).unwrap();
    assert_eq!((saved.width(), saved.height()), (width, height));
    assert_eq!(
        view.ask(r#"{"n":10,"op":"pick","x":32,"y":24}"#),
        serde_json::json!({"n":10,"ok":true,"hit":null})
    );
    assert_eq!(
        view.ask(r#"{"n":11,"op":"bye"}"#),
        serde_json::json!({"n":11,"ok":true})
    );
    assert_eq!(view.code.recv_timeout(Duration::from_secs(10)), Ok(0));
}

/// Three seconds of the effects, seen from 25 units before the row with the most emitters, into
/// `%TEMP%\worldview-<name>-effects.png`.
fn effects_close_up(
    renderer: &mut crate::win::Renderer,
    effects: &mut crate::effects::Effects,
    name: &str,
) {
    let Some(row) = effects.rows.iter().max_by_key(|r| r.parts.len()) else {
        return;
    };
    let at = [row.basis[9], row.basis[10], row.basis[11]];
    let (eye, target) = (
        [at[0] - 18.0, at[1] + 8.0, at[2] - 18.0],
        [at[0], at[1] + 3.0, at[2]],
    );
    for _ in 0..180 {
        effects.step(eye, 500.0);
    }
    let (right, up, forward) = crate::view::axes(eye, target);
    let pictures = effects.pictures([right, up, forward], eye, 500.0);
    eprintln!("{name}: effect row at {at:?}, {} pictures", pictures.len());
    let frame = crate::win::Frame {
        eye,
        target,
        light: crate::view::light(&crate::protocol::Look::default()),
        pictures,
    };
    // Both slots are free again only after a resize.
    renderer.resize(640, 480).unwrap();
    assert!(renderer.draw(&frame).unwrap().is_some());
    let png = std::env::temp_dir().join(format!("worldview-{name}-effects.png"));
    renderer.save(&png).unwrap();
    eprintln!("{name}: effects drawn into {}", png.display());
}

/// The studio's compositor on the view's adapter, showing its two slots of `width` x `height`.
fn studio_for(view: &View, width: u32, height: u32) -> (TestWindow, Compositor) {
    let luid =
        u64::from_str_radix(&view.line()["hello"]["luid"].as_str().unwrap()[2..], 16).unwrap();
    let sized = view.ask(&format!(
        r#"{{"n":1,"op":"size","width":{width},"height":{height}}}"#
    ));
    let handles: [u64; 2] = serde_json::from_value(sized["handles"].clone()).unwrap();
    let window = TestWindow::new().unwrap();
    let mut studio = Compositor::new(window.hwnd(), luid).unwrap();
    let rect = Rect {
        x: 0,
        y: 0,
        width,
        height,
    };
    studio.place(rect).unwrap();
    studio.open_frames(-1, handles, width, height).unwrap();
    (window, studio)
}

/// Sends `line` and reads up to its answer, giving back the slot of every frame on the way.
fn answer_amid_frames(view: &View, studio: &mut Compositor, line: &str) -> Value {
    view.send.send(line.to_owned()).unwrap();
    loop {
        let next = view.line();
        match next["frame"]["slot"].as_u64() {
            Some(slot) => studio.show(slot as u8).unwrap(),
            None => return next,
        }
    }
}

/// Takes the next frame and gives its slot back.
fn shown(view: &View, studio: &mut Compositor) -> Value {
    let frame = view.line();
    let slot = frame["frame"]["slot"].as_u64().expect("a frame");
    studio.show(slot as u8).unwrap();
    frame
}

/// Monsters and NPCs without tables in the client stand as markers: the list is answered, then its event, then a
/// frame; one outside the map is skipped; a marker is picked as list 255 with its key and list.
#[test]
fn actors_are_answered_then_reported_then_drawn_and_picked() {
    let client = tiny_client();
    let view = View::start();
    let (_window, mut studio) = studio_for(&view, 64, 48);
    assert_eq!(view.ask(&open_line(2, client.path(), 7))["ok"], true);
    shown(&view, &mut studio);
    assert_eq!(
        view.ask(r#"{"n":3,"op":"camera","eye":[2,1,-3],"target":[2,1,2]}"#)["ok"],
        true
    );
    shown(&view, &mut studio);
    let list = r#"[{"key":10,"kind":"monster","id":7,"x":2,"z":2,"facing":180},
        {"key":11,"kind":"npc","type":1,"id":2,"x":3,"y":0,"z":3,"heading":90},
        {"key":12,"kind":"monster","id":7,"x":90,"z":2,"facing":0}]"#
        .replace('\n', "");
    let answer = view.ask(&format!(
        r#"{{"n":4,"op":"actors","list":3,"actors":{list}}}"#
    ));
    assert_eq!(answer, serde_json::json!({"n":4,"ok":true,"list":3}));
    let event = view.line();
    let done = &event["actors"];
    assert_eq!(
        (
            done["list"].as_u64(),
            done["drawn"].as_u64(),
            done["skipped"].as_u64()
        ),
        (Some(3), Some(2), Some(1))
    );
    assert!(
        done["why"].as_array().is_some_and(|w| w.len() == 3),
        "{done}"
    );
    assert_eq!(
        done["looks"],
        serde_json::json!([{"id":7,"name":"","level":0}])
    );
    assert_eq!(shown(&view, &mut studio)["frame"]["n"], 4);
    let pixels = studio.read_back();
    let middle = &pixels[((24 * 64 + 32) * 4) as usize..][..4];
    assert!(
        middle[0] > middle[1] + 40 && middle[0] > middle[2] + 40,
        "the red marker: {middle:?}"
    );
    let hit = &view.ask(r#"{"n":5,"op":"pick","x":32,"y":24}"#)["hit"];
    assert_eq!(
        (
            hit["list"].as_u64(),
            hit["row"].as_u64(),
            hit["key"].as_u64(),
            hit["actors"].as_u64()
        ),
        (Some(255), Some(0), Some(10), Some(3))
    );
    assert_eq!(hit["kind"], "monster");
    // Its outline is the marker's own box as placed (0.8 wide, 2 high, standing at x 2, z 2), not its sphere's.
    let corners: Vec<[f32; 3]> = serde_json::from_value(hit["corners"].clone()).unwrap();
    assert_eq!(corners.len(), 8);
    let (lo, hi) = (corners[0], corners[7]);
    let span = |k: usize| (hi[k] - lo[k]).abs();
    assert!(
        (span(0) - 0.8).abs() < 1e-4
            && (span(1) - 2.0).abs() < 1e-4
            && (span(2) - 0.8).abs() < 1e-4
    );
    assert!(
        ((lo[0] + hi[0]) / 2.0 - 2.0).abs() < 1e-4 && ((lo[2] + hi[2]) / 2.0 - 2.0).abs() < 1e-4
    );
    // Beside the marker (0.9 to its left, inside its sphere of radius 1.1), nothing is picked.
    assert_eq!(
        view.ask(r#"{"n":6,"op":"pick","x":25,"y":24}"#)["hit"],
        Value::Null
    );
    assert_eq!(view.ask(r#"{"n":7,"op":"bye"}"#)["ok"], true);
}

/// Real (`STUDIO_LEGACY_SAMPLES`): ten monsters of Episode 8's first map drawn in a row, close up, into
/// `%TEMP%\worldview-EP8-actors.png`; each is a model or its reason is given.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_monsters_stand_on_the_first_map() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    let sah = samples.join("EP8").join("data.sah");
    if !sah.is_file() {
        eprintln!("EP8: no data.sah, skipped");
        return;
    }
    let map = crate::scene::Client::open(&sah).unwrap().maps()[0];
    let (scene, _) = crate::scene::load(&Open {
        source: sah.clone(),
        map,
        x: 1024.0,
        z: 1024.0,
        revision: 1,
        world: None,
    })
    .unwrap();
    let g = scene.ground(1024.0, 1024.0);
    let view = View::start();
    let (_window, mut studio) = studio_for(&view, 960, 540);
    let open = format!(
        r#"{{"n":2,"op":"open","source":{},"keys":{{"pack":null,"content":null}},"map":{map},"x":1024,"z":1024,"revision":1}}"#,
        Value::from(sah.to_str().unwrap())
    );
    assert_eq!(
        answer_amid_frames(&view, &mut studio, &open)["ok"],
        true,
        "open"
    );
    shown(&view, &mut studio);
    let camera = format!(
        r#"{{"n":3,"op":"camera","eye":[1024,{},1010],"target":[1024,{},1024]}}"#,
        g + 5.0,
        g + 1.5
    );
    assert_eq!(answer_amid_frames(&view, &mut studio, &camera)["ok"], true);
    shown(&view, &mut studio);
    let actors: Vec<String> = (1..=10)
        .map(|k| {
            format!(
                r#"{{"key":{k},"kind":"monster","id":{k},"x":{},"z":1024,"facing":180}}"#,
                1012.0 + 2.6 * k as f32
            )
        })
        .chain((1..=2).map(|t| {
            format!(
                r#"{{"key":{},"kind":"npc","type":{t},"id":1,"x":{},"y":{g},"z":1030,"heading":0}}"#,
                20 + t,
                1020.0 + 6.0 * t as f32
            )
        }))
        .collect();
    let line = format!(
        r#"{{"n":4,"op":"actors","list":1,"actors":[{}]}}"#,
        actors.join(",")
    );
    assert_eq!(answer_amid_frames(&view, &mut studio, &line)["ok"], true);
    let event = view.line();
    eprintln!("{event}");
    assert_eq!(event["actors"]["drawn"], 12);
    shown(&view, &mut studio);
    let png = std::env::temp_dir().join("worldview-EP8-actors.png");
    let save = format!(
        r#"{{"n":5,"op":"save","path":{}}}"#,
        Value::from(png.to_str().unwrap())
    );
    assert_eq!(answer_amid_frames(&view, &mut studio, &save)["ok"], true);
    eprintln!("drawn into {}", png.display());
    // Looking at an effect row: frames keep coming with no request, as its pictures move.
    let rows = scene.effects.as_ref().map(|e| &e.rows);
    if let Some(row) = rows.and_then(|r| r.iter().max_by_key(|r| r.parts.len())) {
        let at = [row.basis[9], row.basis[10], row.basis[11]];
        let camera = format!(
            r#"{{"n":7,"op":"camera","eye":[{},{},{}],"target":[{},{},{}]}}"#,
            at[0] - 18.0,
            at[1] + 8.0,
            at[2] - 18.0,
            at[0],
            at[1] + 3.0,
            at[2]
        );
        assert_eq!(answer_amid_frames(&view, &mut studio, &camera)["ok"], true);
        let first = shown(&view, &mut studio)["frame"]["seq"].as_u64().unwrap();
        for k in 1..=3 {
            let frame = shown(&view, &mut studio);
            assert_eq!(frame["frame"]["n"], 7);
            assert_eq!(frame["frame"]["seq"].as_u64(), Some(first + k));
        }
        let png = std::env::temp_dir().join("worldview-EP8-moving.png");
        let save = format!(
            r#"{{"n":8,"op":"save","path":{}}}"#,
            Value::from(png.to_str().unwrap())
        );
        assert_eq!(answer_amid_frames(&view, &mut studio, &save)["ok"], true);
        eprintln!("moving effects drawn into {}", png.display());
    }
    let bye = answer_amid_frames(&view, &mut studio, r#"{"n":6,"op":"bye"}"#);
    assert_eq!(bye["ok"], true);
}

/// Real (`STUDIO_LEGACY_SAMPLES`): the first maps of each sample client (`EP4`, `EP5`, `EP6`, `EP8`, each a `data.sah`
/// and `data.saf`) read and, the first of each, drawn once on the graphics card, each within the 30 s an open may take.
/// Ignored unless asked for (`--ignored`); unset, it fails.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_clients_maps_open_and_draw_in_time() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let sah = samples.join(name).join("data.sah");
        if !sah.is_file() {
            eprintln!("{name}: no data.sah, skipped");
            continue;
        }
        let maps = crate::scene::Client::open(&sah).unwrap().maps();
        for (k, &map) in maps.iter().take(3).enumerate() {
            let started = std::time::Instant::now();
            let open = Open {
                source: sah.clone(),
                map,
                x: 1024.0,
                z: 1024.0,
                revision: 1,
                world: None,
            };
            let (mut scene, _) = match crate::scene::load(&open) {
                Ok(scene) => scene,
                Err(e) => {
                    eprintln!("{name} map {map}: refused: {e}");
                    continue;
                }
            };
            let read = started.elapsed();
            if k == 0 {
                let mut renderer = crate::win::Renderer::new(false).unwrap();
                renderer.resize(640, 480).unwrap();
                renderer.load(&scene).unwrap();
                let ground = scene.ground(1024.0, 1024.0);
                let frame = crate::win::Frame {
                    eye: [1024.0, ground + 300.0, 700.0],
                    target: [1024.0, ground, 1024.0],
                    light: crate::view::light(&crate::protocol::Look {
                        lighting: crate::protocol::Lighting::Ultra,
                        ..crate::protocol::Look::default()
                    }),
                    pictures: Vec::new(),
                };
                assert!(renderer.draw(&frame).unwrap().is_some());
                let png = std::env::temp_dir().join(format!("worldview-{name}-{map}.png"));
                renderer.save(&png).unwrap();
                eprintln!("{name} map {map}: drawn into {}", png.display());
                if let Some(effects) = scene.effects.as_mut() {
                    effects_close_up(&mut renderer, effects, &format!("{name}-{map}"));
                }
            }
            let instances: usize = scene.models.iter().map(|m| m.instances.len()).sum();
            if let Some(e) = &scene.effects {
                let parts: usize = e.rows.iter().map(|r| r.parts.len()).sum();
                let drawn = e.records.iter().filter(|r| r.blend.is_some()).count();
                eprintln!(
                    "{name} map {map}: {} effect rows ({parts} emitters), {} records ({drawn} drawn)",
                    e.rows.len(),
                    e.records.len()
                );
            }
            eprintln!(
                "{name} map {map}: fog {:?}, side {}, {} models ({instances} placed, {} skipped), {} textures ({} skipped), \
                 read in {read:?}, ready in {:?}",
                scene.fog,
                scene.side,
                scene.models.len(),
                scene.skipped_models,
                scene.textures.len(),
                scene.skipped_textures,
                started.elapsed()
            );
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "{name} map {map}"
            );
        }
    }
}

/// Probe (`STUDIO_LEGACY_SAMPLES`): each sample client's portals on its first maps, the effect row nearest each.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_portals_and_their_effects() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let sah = samples.join(name).join("data.sah");
        if !sah.is_file() {
            continue;
        }
        let client = crate::scene::Client::open(&sah).unwrap();
        for map in client.maps().into_iter().take(4) {
            let path = format!("world\\{map}.wld");
            let Some(bytes) = client.read(path.as_bytes(), &[]) else {
                continue;
            };
            let Ok(opened) = studio_formats::legacy::world::read(&path, &bytes, client.episode8)
            else {
                continue;
            };
            let studio_formats::world::scene::WorldModel::World(w) = opened.value else {
                continue;
            };
            eprintln!(
                "{name} map {map}: effect file {:?}, water {:?}, {} portals, {} effect rows",
                String::from_utf8_lossy(&w.effect_file),
                String::from_utf8_lossy(&w.water),
                w.portals.len(),
                w.effects.len()
            );
            for p in w.portals.iter().take(4) {
                let c = [
                    (p.minimum.x + p.maximum.x) / 2.0,
                    (p.minimum.y + p.maximum.y) / 2.0,
                    (p.minimum.z + p.maximum.z) / 2.0,
                ];
                let near = w
                    .effects
                    .iter()
                    .map(|e| {
                        let d = ((e.position.x - c[0]).powi(2)
                            + (e.position.y - c[1]).powi(2)
                            + (e.position.z - c[2]).powi(2))
                        .sqrt();
                        (d, e.sequence)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                eprintln!(
                    "  portal {c:?} to map {}: nearest effect row {near:?}",
                    p.destination_map
                );
            }
        }
    }
}

/// Real (`STUDIO_LEGACY_SAMPLES`): the portal to map 3 of the first map, two seconds into its effect, into
/// `%TEMP%\worldview-<EP>-portal.png`.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_portal_swirls() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let sah = samples.join(name).join("data.sah");
        if !sah.is_file() {
            continue;
        }
        let open = Open {
            source: sah.clone(),
            map: 0,
            x: 1325.0,
            z: 958.0,
            revision: 1,
            world: None,
        };
        let Ok((mut scene, _)) = crate::scene::load(&open) else {
            continue;
        };
        let at = [1325.1455, 26.47765, 958.7509];
        let (eye, target) = (
            [at[0] - 5.0, at[1] + 11.0, at[2] - 9.0],
            [at[0], at[1] + 3.0, at[2]],
        );
        let Some(effects) = scene.effects.as_mut() else {
            continue;
        };
        let row = effects.rows.iter().min_by(|a, b| {
            let d = |r: &crate::effects::Row| {
                (r.basis[9] - at[0]).powi(2) + (r.basis[11] - at[2]).powi(2)
            };
            d(a).total_cmp(&d(b))
        });
        for part in row.map(|r| r.parts.as_slice()).unwrap_or_default() {
            let r = &effects.records[part.record].eft;
            eprintln!(
                "{name} portal emitter {}: mesh {} animation {} blend {:?} mesh {:?}",
                part.record,
                r.mesh_index,
                r.mesh_animation,
                effects.records[part.record].blend,
                effects.records[part.record].mesh.as_ref().map(|m| (
                    m.frames.len(),
                    m.indices.len(),
                    m.frames[0].1.len()
                ))
            );
        }
        for _ in 0..120 {
            effects.step(eye, 500.0);
        }
        let (right, up, forward) = crate::view::axes(eye, target);
        let pictures = effects.pictures([right, up, forward], eye, 500.0);
        let mut renderer = crate::win::Renderer::new(false).unwrap();
        renderer.resize(800, 600).unwrap();
        renderer.load(&scene).unwrap();
        let frame = crate::win::Frame {
            eye,
            target,
            light: crate::view::light(&crate::protocol::Look::default()),
            pictures,
        };
        assert!(renderer.draw(&frame).unwrap().is_some());
        let png = std::env::temp_dir().join(format!("worldview-{name}-portal.png"));
        renderer.save(&png).unwrap();
        eprintln!("{name}: portal drawn into {}", png.display());
    }
}

/// Real (`STUDIO_LEGACY_SAMPLES`): the first map's water seen where the ground is lowest, into
/// `%TEMP%\worldview-<EP>-water.png`.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_water_where_the_ground_is_low() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let sah = samples.join(name).join("data.sah");
        if !sah.is_file() {
            continue;
        }
        let open = Open {
            source: sah.clone(),
            map: 0,
            x: 0.0,
            z: 0.0,
            revision: 1,
            world: None,
        };
        let Ok((mut scene, _)) = crate::scene::load(&open) else {
            continue;
        };
        let Some(terrain) = &scene.terrain else {
            continue;
        };
        let side = terrain.side as usize;
        let h = |r: usize, c: usize| terrain.heights[r.min(side - 1) * side + c.min(side - 1)];
        // The sample with the most ground under the water within 24 samples around it.
        let low = (0..side * side)
            .step_by(7)
            .max_by_key(|&i| {
                let (r, c) = (i / side, i % side);
                (0..12)
                    .flat_map(|a| (0..12).map(move |b| (a, b)))
                    .filter(|&(a, b)| h(r + a * 2, c + b * 2) < -1.0)
                    .count()
            })
            .unwrap();
        let at = [
            (low % side) as f32 * 2.0,
            terrain.heights[low],
            (low / side) as f32 * 2.0,
        ];
        let effects = scene.effects.as_mut().unwrap();
        let water = effects.water.as_ref().map(|w| {
            (
                w.frames.len(),
                format!("{:08x}", w.colour),
                w.interval,
                w.tile,
            )
        });
        eprintln!("{name}: lowest ground {at:?}; water {water:?}");
        for _ in 0..30 {
            effects.step(at, 300.0);
        }
        let (eye, target) = (
            [at[0] - 10.0, 35.0, at[2] - 30.0],
            [at[0] + 12.0, 0.0, at[2] + 24.0],
        );
        let (right, up, forward) = crate::view::axes(eye, target);
        let pictures = effects.pictures([right, up, forward], eye, 300.0);
        let mut renderer = crate::win::Renderer::new(false).unwrap();
        renderer.resize(800, 600).unwrap();
        renderer.load(&scene).unwrap();
        let light = crate::view::light(&crate::protocol::Look {
            lighting: crate::protocol::Lighting::Ultra,
            ..Default::default()
        });
        assert!(
            renderer
                .draw(&crate::win::Frame {
                    eye,
                    target,
                    light,
                    pictures
                })
                .unwrap()
                .is_some()
        );
        let png = std::env::temp_dir().join(format!("worldview-{name}-water.png"));
        renderer.save(&png).unwrap();
        eprintln!("{name}: water drawn into {}", png.display());
    }
}

/// Real (`STUDIO_LEGACY_SAMPLES`): Episode 8's first map in each look, into `%TEMP%\worldview-look-<name>.png`.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_looks_differ() {
    use crate::protocol::{Lighting, Look, Season};
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    let sah = samples.join("EP8").join("data.sah");
    if !sah.is_file() {
        return;
    }
    let open = Open {
        source: sah,
        map: 0,
        x: 1024.0,
        z: 1024.0,
        revision: 1,
        world: None,
    };
    let (scene, _) = crate::scene::load(&open).unwrap();
    let g = scene.ground(1024.0, 1024.0);
    let mut renderer = crate::win::Renderer::new(false).unwrap();
    renderer.load(&scene).unwrap();
    let base = Look::default();
    let looks = [
        ("original", base),
        (
            "modern",
            Look {
                lighting: Lighting::Modern,
                ..base
            },
        ),
        (
            "ultra",
            Look {
                lighting: Lighting::Ultra,
                ..base
            },
        ),
        (
            "players",
            Look {
                as_players: true,
                ..base
            },
        ),
        (
            "dawn",
            Look {
                minute: Some(380),
                ..base
            },
        ),
        (
            "night",
            Look {
                minute: Some(60),
                ..base
            },
        ),
        ("snow", Look { snow: true, ..base }),
        (
            "season-before",
            Look {
                season: Season::Before,
                ..base
            },
        ),
        (
            "season-active",
            Look {
                season: Season::Active,
                ..base
            },
        ),
    ];
    let mut pixels = Vec::new();
    for (name, look) in looks {
        renderer.resize(480, 300).unwrap();
        let frame = crate::win::Frame {
            eye: [1024.0, g + 80.0, 860.0],
            target: [1024.0, g, 1024.0],
            light: crate::view::light(&look),
            pictures: Vec::new(),
        };
        assert!(renderer.draw(&frame).unwrap().is_some());
        let png = std::env::temp_dir().join(format!("worldview-look-{name}.png"));
        renderer.save(&png).unwrap();
        let mean: u64 = image::open(&png)
            .unwrap()
            .to_rgb8()
            .pixels()
            .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
            .sum();
        eprintln!("{name}: {}", png.display());
        pixels.push((name, mean));
    }
    // Every look changes the picture; snow and the active season are the same snow.
    for (k, a) in pixels.iter().enumerate() {
        for b in pixels[k + 1..]
            .iter()
            .filter(|b| (a.0, b.0) != ("snow", "season-active"))
        {
            assert_ne!(a.1, b.1, "{} and {} look alike", a.0, b.0);
        }
    }
}

/// Real (`STUDIO_FOLDER_CLIENT`, a client's `data` folder): map 1 seen whole from above its south-west corner, into
/// `%TEMP%\worldview-folder-1.png`.
#[test]
fn real_folder_client_map_one() {
    let Some(folder) = std::env::var_os("STUDIO_FOLDER_CLIENT").map(std::path::PathBuf::from)
    else {
        return;
    };
    let open = Open {
        source: folder,
        map: 1,
        x: 1024.0,
        z: 1024.0,
        revision: 1,
        world: None,
    };
    let (mut scene, _) = crate::scene::load(&open).unwrap();
    let water = scene
        .effects
        .as_ref()
        .and_then(|e| e.water.as_ref())
        .map(|w| (w.frames.len(), w.frames.iter().flatten().count(), w.tile));
    let layers: Vec<_> = scene
        .terrain
        .as_ref()
        .unwrap()
        .parts
        .iter()
        .map(|p| (p.texture, p.tile))
        .collect();
    eprintln!(
        "water {water:?}; ground parts {layers:?}; skipped textures {}",
        scene.skipped_textures
    );
    for list in 0..7u8 {
        let picks = scene.picks.iter().filter(|p| p.list == list).count();
        eprintln!("list {list}: {picks} placed");
    }
    eprintln!(
        "models {} skipped {}",
        scene.models.len(),
        scene.skipped_models
    );
    let h = &scene.terrain.as_ref().unwrap().heights;
    let below = h.iter().filter(|v| **v < 0.0).count();
    eprintln!(
        "heights {} to {}, {below} of {} below 0",
        h.iter().copied().fold(f32::MAX, f32::min),
        h.iter().copied().fold(f32::MIN, f32::max),
        h.len()
    );
    let suffix = std::env::var("STUDIO_PNG_SUFFIX").unwrap_or_default();
    let g = scene
        .picks
        .iter()
        .filter(|p| p.list == 3)
        .nth(20000)
        .unwrap();
    eprintln!("grass {:?} {} {}", g.center, g.radius, g.model);
    let views = [
        ("whole", [-250.0, 1400.0, -250.0], [1024.0, 0.0, 1024.0]),
        ("near", [900.0, 160.0, 900.0], [1060.0, 40.0, 1060.0]),
        (
            "grass",
            [g.center[0] - 12.0, g.center[1] + 4.0, g.center[2] - 12.0],
            g.center,
        ),
    ];
    for (name, eye, target) in views {
        // The test hands no slot back, and a renderer has two.
        let mut renderer = crate::win::Renderer::new(false).unwrap();
        renderer.resize(1280, 720).unwrap();
        renderer.load(&scene).unwrap();
        let (right, up, forward) = crate::view::axes(eye, target);
        let pictures = scene
            .effects
            .as_mut()
            .map(|e| e.pictures([right, up, forward], eye, 600.0))
            .unwrap_or_default();
        let frame = crate::win::Frame {
            eye,
            target,
            light: crate::view::light(&crate::protocol::Look::default()),
            pictures,
        };
        assert!(renderer.draw(&frame).unwrap().is_some());
        let png = std::env::temp_dir().join(format!("worldview-folder-1-{name}{suffix}.png"));
        renderer.save(&png).unwrap();
        eprintln!("drawn into {}", png.display());
    }
}

/// Real (`SHAIYA_CORPUS_DIR`, a client holding `data.sah`; skipped when it is not set, unless
/// `STUDIO_REQUIRE_REAL_DATA=1`): map 0 in the Original light at morning, noon, evening and night, into
/// `%TEMP%\worldview-time-<name>.png`. Each time is a different picture, and noon the brightest.
#[test]
fn real_time_of_day_changes_the_original_light() {
    use crate::protocol::Look;
    let corpus = std::env::var_os("SHAIYA_CORPUS_DIR").map(std::path::PathBuf::from);
    let Some(sah) = corpus.map(|d| d.join("data.sah")).filter(|s| s.is_file()) else {
        let required = std::env::var("STUDIO_REQUIRE_REAL_DATA").is_ok_and(|v| v == "1");
        assert!(
            !required,
            "SHAIYA_CORPUS_DIR names no folder holding data.sah"
        );
        eprintln!("skipped: SHAIYA_CORPUS_DIR names no folder holding data.sah");
        return;
    };
    let open = Open {
        source: sah,
        map: 0,
        x: 1024.0,
        z: 1024.0,
        revision: 1,
        world: None,
    };
    let (scene, _) = crate::scene::load(&open).unwrap();
    let g = scene.ground(1024.0, 1024.0);
    let mut renderer = crate::win::Renderer::new(false).unwrap();
    renderer.load(&scene).unwrap();
    let mut means = Vec::new();
    for (name, minute) in [
        ("morning", 450),
        ("noon", 720),
        ("evening", 1110),
        ("night", 60),
    ] {
        renderer.resize(480, 300).unwrap();
        let frame = crate::win::Frame {
            eye: [1024.0, g + 80.0, 860.0],
            target: [1024.0, g, 1024.0],
            light: crate::view::light(&Look {
                minute: Some(minute),
                ..Look::default()
            }),
            pictures: Vec::new(),
        };
        assert!(renderer.draw(&frame).unwrap().is_some());
        let png = std::env::temp_dir().join(format!("worldview-time-{name}.png"));
        renderer.save(&png).unwrap();
        let mean: u64 = image::open(&png)
            .unwrap()
            .to_rgb8()
            .pixels()
            .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
            .sum();
        eprintln!("{name}: {} ({mean})", png.display());
        means.push((name, mean));
    }
    for (k, a) in means.iter().enumerate() {
        for b in &means[k + 1..] {
            assert_ne!(a.1, b.1, "{} and {} look alike", a.0, b.0);
        }
    }
    let noon = means[1].1;
    assert!(means.iter().all(|m| m.1 <= noon), "{means:?}");
    assert!(means[3].1 < noon / 2, "night is not dark: {means:?}");
}

/// Real (`SHAIYA_CORPUS_DIR`, a client holding `data.sah`; skipped when it is not set, unless
/// `STUDIO_REQUIRE_REAL_DATA=1`): on map 0, a pick tests the triangles of only the few placements nearest the eye,
/// and names the same placement at the same distance as testing every one the ray's sphere cull lets through. Prints
/// the time per pick.
#[test]
fn real_pick_tests_few_models_and_agrees_with_every_model() {
    use crate::pick::{hit_shape, nearest};
    let corpus = std::env::var_os("SHAIYA_CORPUS_DIR").map(std::path::PathBuf::from);
    let Some(sah) = corpus.map(|d| d.join("data.sah")).filter(|s| s.is_file()) else {
        let required = std::env::var("STUDIO_REQUIRE_REAL_DATA").is_ok_and(|v| v == "1");
        assert!(
            !required,
            "SHAIYA_CORPUS_DIR names no folder holding data.sah"
        );
        eprintln!("skipped: SHAIYA_CORPUS_DIR names no folder holding data.sah");
        return;
    };
    let open = Open {
        source: sah,
        map: 0,
        x: 1024.0,
        z: 1024.0,
        revision: 1,
        world: None,
    };
    let (scene, _) = crate::scene::load(&open).unwrap();
    let g = scene.ground(1024.0, 1024.0);
    let (eye, target) = ([1024.0, g + 6.0, 700.0], [1024.0, g + 4.0, 1024.0]);
    let (w, h) = (96, 60);
    let rays: Vec<_> = (0..w * h)
        .map(|k| crate::view::ray(eye, target, w, h, k % w, k / w))
        .collect();
    let all = |(o, d): (crate::view::V3, crate::view::V3)| {
        (scene.picks.iter().enumerate())
            .filter(|(_, p)| crate::view::hit_sphere(o, d, p.center, p.radius).is_some())
            .filter_map(|(k, p)| hit_shape(o, d, &p.instance, &p.shape).map(|t| (t, k)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let started = std::time::Instant::now();
    let fast: Vec<_> = (rays.iter())
        .map(|&(o, d)| {
            nearest(o, d, scene.picks.iter().enumerate(), |(_, p)| {
                (p.center, p.radius, &p.instance, &p.shape)
            })
            .map(|(t, (k, _))| (t, k))
        })
        .collect();
    let fast_time = started.elapsed();
    let started = std::time::Instant::now();
    let slow: Vec<_> = rays.iter().map(|&r| all(r)).collect();
    let slow_time = started.elapsed();
    let triangles: usize = scene.picks.iter().map(|p| p.shape.triangles.len()).sum();
    let hits = fast.iter().flatten().count();
    eprintln!(
        "{} placements, {triangles} triangles placed; {} picks, {hits} hits: {:?} a pick nearest first, {:?} testing \
         every culled one",
        scene.picks.len(),
        rays.len(),
        fast_time / rays.len() as u32,
        slow_time / rays.len() as u32
    );
    assert!(hits > 0);
    // The same distance each time (two placements met at one distance may be named either way).
    let distance =
        |v: &[Option<(f32, usize)>]| v.iter().map(|h| h.map(|(t, _)| t)).collect::<Vec<_>>();
    assert_eq!(distance(&fast), distance(&slow));
}
