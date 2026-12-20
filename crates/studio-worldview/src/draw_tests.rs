//! Leaving out what a view cannot see changes no pixel: a made-up scene on WARP, drawn with everything and with
//! what is in view, from many cameras; the counters a frame leaves; and, over real clients, the measurement of both.

use std::time::Duration;

use super::{View, open_line, studio_for, tiny_client};
use crate::counters::Counters;
use crate::pick::Shape;
use crate::pick::grid_tests::Lcg;
use crate::protocol::{Look, Open};
use crate::scene::{Mesh, Model, Part, Scene, Terrain};
use crate::view::V3;
use crate::win::{Frame, Renderer};

/// The made-up field's side, in units, and its samples a side (2 units apart).
const SIDE: f32 = 256.0;
const SAMPLES: usize = 129;

fn height(x: f32, z: f32) -> f32 {
    6.0 * ((x * 0.05).sin() + (z * 0.07).cos())
}

/// The ground as the scene makes one: squares row after row, some of them a second material's.
fn ground() -> Terrain {
    let vertices: Vec<[f32; 6]> = (0..SAMPLES * SAMPLES)
        .map(|i| {
            let (x, z) = ((i % SAMPLES) as f32 * 2.0, (i / SAMPLES) as f32 * 2.0);
            [x, height(x, z), z, 0.0, 1.0, 0.0]
        })
        .collect();
    let mut parts = [Vec::new(), Vec::new()];
    for r in 0..SAMPLES - 1 {
        for c in 0..SAMPLES - 1 {
            let a = (r * SAMPLES + c) as u32;
            let (b, d, e) = (a + 1, a + SAMPLES as u32, a + SAMPLES as u32 + 1);
            parts[usize::from((r / 5 + c / 7) % 3 == 0)].extend_from_slice(&[a, d, b, b, d, e]);
        }
    }
    Terrain {
        side: SAMPLES as u32,
        heights: vertices.iter().map(|v| v[1]).collect(),
        vertices,
        parts: parts
            .into_iter()
            .map(|indices| Part {
                texture: None,
                tile: 8.0,
                indices,
            })
            .collect(),
    }
}

/// A box model `half` wide each way from its middle at `half[1]` up, each corner its own colour: two of them placed
/// into one another show which was drawn first.
fn box_model(half: V3, tint: u32, grass: bool) -> Model {
    let vertices: Vec<[f32; 9]> = (0..8u32)
        .map(|i| {
            let sign = |bit: u32| if i & bit == 0 { -1.0 } else { 1.0 };
            let colour = 0xFF00_0000 | (tint ^ (i * 0x0020_3050));
            [
                sign(1) * half[0],
                half[1] + sign(2) * half[1],
                sign(4) * half[2],
                sign(1),
                sign(2),
                sign(4),
                0.0,
                0.0,
                f32::from_bits(colour),
            ]
        })
        .collect();
    let faces = [
        [0, 1, 3, 2],
        [4, 6, 7, 5],
        [0, 4, 5, 1],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 5, 7, 3],
    ];
    let indices = faces
        .iter()
        .flat_map(|&[a, b, c, d]| [a, b, c, a, c, d])
        .collect();
    let meshes = vec![Mesh {
        vertices,
        indices,
        texture: None,
    }];
    let (lo, hi) = ([-half[0], 0.0, -half[2]], [half[0], half[1] * 2.0, half[2]]);
    Model {
        shape: Shape::of(&meshes, lo, hi),
        meshes,
        center: [0.0, half[1], 0.0],
        radius: (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt(),
        instances: Vec::new(),
        grass,
    }
}

fn standing(x: f32, z: f32, turn: f32, size: f32) -> [f32; 12] {
    let (sin, cos) = turn.sin_cos();
    [
        cos * size,
        0.0,
        -sin * size,
        0.0,
        size,
        0.0,
        sin * size,
        0.0,
        cos * size,
        x,
        height(x, z) - 0.2,
        z,
    ]
}

/// A made-up map: hilly ground of two materials, posts and halls laid in strips, a few thrown anywhere, pairs of
/// halls standing in one another (so the order they are drawn in shows), and grass.
fn made_up() -> Scene {
    let mut lcg = Lcg(41);
    let mut models = vec![
        box_model([0.4, 3.0, 0.4], 0x00C0_6030, false),
        box_model([5.0, 3.0, 8.0], 0x0030_70C0, false),
        box_model([2.0, 5.0, 2.0], 0x0090_9020, false),
        box_model([0.3, 0.4, 0.05], 0x0020_C040, true),
        box_model([30.0, 0.5, 2.0], 0x00B0_30B0, false),
    ];
    // Posts: strip after strip, as a map's rows often lie.
    for strip in 0..32 {
        for k in 0..40 {
            let (x, z) = (
                k as f32 * 6.4 + lcg.between(0.0, 3.0),
                strip as f32 * 8.0 + lcg.between(0.0, 8.0),
            );
            models[0]
                .instances
                .push(standing(x, z, lcg.between(0.0, 6.0), lcg.between(0.5, 2.0)));
        }
    }
    // Halls: in strips too, every one with a second standing in it, turned a little.
    for strip in 0..8 {
        for k in 0..8 {
            let (x, z) = (
                k as f32 * 32.0 + lcg.between(4.0, 28.0),
                strip as f32 * 32.0 + lcg.between(4.0, 28.0),
            );
            let turn = lcg.between(0.0, 6.0);
            models[1].instances.push(standing(x, z, turn, 1.0));
            models[1].instances.push(standing(x, z, turn + 0.3, 1.0));
        }
    }
    // Towers thrown anywhere, some past the field's edge, in no order.
    for _ in 0..300 {
        let (x, z) = (
            lcg.between(-40.0, SIDE + 40.0),
            lcg.between(-40.0, SIDE + 40.0),
        );
        models[2]
            .instances
            .push(standing(x, z, lcg.between(0.0, 6.0), lcg.between(0.3, 3.0)));
    }
    // Grass, in strips.
    for strip in 0..64 {
        for _ in 0..60 {
            let (x, z) = (
                lcg.between(0.0, SIDE),
                strip as f32 * 4.0 + lcg.between(0.0, 4.0),
            );
            models[3]
                .instances
                .push(standing(x, z, lcg.between(0.0, 6.0), 1.0));
        }
    }
    // Long walls: far wider than they are deep, turned any way, so most are partly in view.
    for _ in 0..60 {
        let (x, z) = (lcg.between(0.0, SIDE), lcg.between(0.0, SIDE));
        models[4]
            .instances
            .push(standing(x, z, lcg.between(0.0, 6.0), 1.0));
    }
    Scene {
        map: 1,
        side: SIDE as u32,
        terrain: Some(ground()),
        textures: Vec::new(),
        models,
        picks: Vec::new(),
        fog: [200.0, 500.0],
        effects: None,
        skipped_models: 0,
        skipped_textures: 0,
    }
}

/// The cameras the made-up map is drawn from: eye, target, and whether as players see it.
fn cameras() -> Vec<(V3, V3, bool)> {
    let mut lcg = Lcg(43);
    let mut cameras = vec![
        // Everything, from above.
        ([128.0, 420.0, 127.0], [128.0, 0.0, 128.0], false),
        // As the studio opens a map, and nearer.
        ([128.0, 120.0, -32.0], [128.0, 0.0, 128.0], false),
        ([100.0, 40.0, 60.0], [128.0, 0.0, 128.0], true),
        // From the ground, along the strips and across them.
        ([20.0, 9.0, 128.0], [200.0, 6.0, 128.0], false),
        ([128.0, 9.0, 20.0], [128.0, 6.0, 200.0], true),
        // Out over the field's edge, and away from it.
        ([250.0, 30.0, 250.0], [400.0, 0.0, 400.0], false),
        ([128.0, 30.0, 128.0], [128.0, 300.0, 129.0], false),
    ];
    for k in 0..17 {
        let eye = [
            lcg.between(-20.0, SIDE + 20.0),
            lcg.between(8.0, 90.0),
            lcg.between(-20.0, SIDE + 20.0),
        ];
        let target = [
            eye[0] + lcg.between(-120.0, 120.0),
            lcg.between(-5.0, 20.0),
            eye[2] + lcg.between(-120.0, 120.0),
        ];
        cameras.push((eye, target, k % 3 == 0));
    }
    cameras
}

fn frame(eye: V3, target: V3, as_players: bool) -> Frame {
    Frame {
        eye,
        target,
        light: crate::view::light(&Look {
            as_players,
            ..Look::default()
        }),
        pictures: Vec::new(),
    }
}

/// Draws `frame` with everything and with what is in view: both pictures and both frames' counters.
fn both(renderer: &mut Renderer, frame: &Frame) -> [(Vec<u8>, Counters); 2] {
    [false, true].map(|cull| {
        renderer.set_culling(cull);
        renderer.draw_alone(frame).unwrap();
        (renderer.pixels().unwrap().2, renderer.counters().0)
    })
}

fn differing(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len());
    (a.chunks(4).zip(b.chunks(4)))
        .filter(|(a, b)| a != b)
        .count()
}

#[test]
fn leaving_out_what_is_not_in_view_changes_no_pixel() {
    let scene = made_up();
    let placed: u32 = scene.models.iter().map(|m| m.instances.len() as u32).sum();
    let ground: u64 = ((SAMPLES - 1) * (SAMPLES - 1) * 2) as u64;
    let mut renderer = Renderer::new(true).unwrap();
    renderer.resize(320, 200).unwrap();
    renderer.load(&scene).unwrap();
    let (mut all, mut seen) = (0u64, 0u64);
    for (k, (eye, target, as_players)) in cameras().into_iter().enumerate() {
        let [(every, counted), (some, left)] = both(&mut renderer, &frame(eye, target, as_players));
        assert_eq!(
            differing(&every, &some),
            0,
            "camera {k} at {eye:?} looking at {target:?}"
        );
        // With everything: each model's mesh in one call, each of the ground's materials in one.
        assert_eq!(
            (
                counted.draw_calls,
                counted.instances_drawn,
                counted.instances
            ),
            (7, placed, placed)
        );
        assert_eq!(
            counted.triangles_drawn,
            ground + u64::from(placed) * 12,
            "camera {k}"
        );
        assert!(left.instances_drawn <= placed && left.triangles_drawn <= counted.triangles_drawn);
        assert_eq!(left.instances, placed);
        if k == 0 {
            // All of it in view: the same calls, of everything, but for the grass too far to be drawn.
            assert!(every.chunks(4).any(|p| p != &every[..4]), "a blank picture");
            assert_eq!(left.draw_calls, 6);
            let grass = scene.models[3].instances.len() as u32;
            assert_eq!(left.instances_drawn, placed - grass);
        }
        all += u64::from(counted.instances_drawn);
        seen += u64::from(left.instances_drawn);
    }
    // A good part of what the cameras cannot see was left out (these models are a few triangles each, so
    // stretches far apart are still drawn as one: see `CALL` in cull.rs).
    assert!(seen * 4 < all * 3, "{seen} of {all} placements drawn");
    eprintln!("made up: {seen} of {all} placements drawn over the cameras");
}

/// The made-up map is one whose picture depends on the order its placements are drawn in, so the test above can
/// tell: with each model's placements in the other order, pixels differ.
#[test]
fn the_made_up_map_shows_the_order_its_placements_are_drawn_in() {
    let scene = made_up();
    let mut other = made_up();
    other.models.iter_mut().for_each(|m| m.instances.reverse());
    let mut renderer = Renderer::new(true).unwrap();
    renderer.resize(320, 200).unwrap();
    let (eye, target, as_players) = cameras()[1];
    let frame = frame(eye, target, as_players);
    let mut pictures = Vec::new();
    for scene in [&scene, &other, &scene] {
        renderer.load(scene).unwrap();
        renderer.draw_alone(&frame).unwrap();
        pictures.push(renderer.pixels().unwrap().2);
    }
    assert_eq!(differing(&pictures[0], &pictures[2]), 0, "the same again");
    let changed = differing(&pictures[0], &pictures[1]);
    assert!(changed > 20, "{changed} pixels differ");
    eprintln!("made up: {changed} pixels differ with the placements in the other order");
}

/// The counters line: after the first frame, with what the graphics card holds and what the frame drew; a value not
/// measured is not in it; no more than two lines a second however many frames are drawn.
#[test]
fn the_counters_follow_the_frames_at_most_twice_a_second() {
    let client = tiny_client();
    let view = View::start();
    let (_window, mut studio) = studio_for(&view, 64, 48);
    assert_eq!(view.ask(&open_line(2, client.path(), 7))["ok"], true);
    super::shown(&view, &mut studio);
    // The first frame's line follows it at once.
    let began = std::time::Instant::now();
    while view.counters.borrow().is_empty() {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "no counters line"
        );
        assert_eq!(view.next(Duration::from_millis(20)), None);
    }
    let first = view.counters.borrow()[0].clone();
    let whole = |name: &str| {
        first[name]
            .as_u64()
            .unwrap_or_else(|| panic!("{name}: {first}"))
    };
    assert_eq!(whole("seq"), 1);
    // The tiny map: 2 x 2 squares of ground of one material, its texture 4 x 4 with its mips, and no model.
    assert_eq!(
        (whole("draw_calls"), whole("triangles_drawn")),
        (1, 8),
        "{first}"
    );
    assert_eq!((whole("instances_drawn"), whole("instances")), (0, 0));
    assert_eq!(
        (whole("textures"), whole("texture_bytes")),
        (1, (16 + 4 + 1) * 4)
    );
    assert_eq!(whole("mesh_bytes"), 9 * 24 + 24 * 4);
    assert!(whole("frame_us") < 10_000_000, "{first}");
    // No pick was made: its time is not there, and neither is a time the graphics card has not given.
    let named = first.as_object().unwrap();
    assert!(!named.contains_key("pick_us"), "{first}");
    assert!(
        named.get("gpu_us").is_none_or(serde_json::Value::is_u64),
        "{first}"
    );
    assert!(
        named.len() == 9 || named.len() == 10,
        "{first}: nothing else is in it"
    );

    // A pick's time is in the next line, with the same frame's counters.
    let n = view.counters.borrow().len();
    assert_eq!(view.ask(r#"{"n":3,"op":"pick","x":32,"y":24}"#)["ok"], true);
    let began = std::time::Instant::now();
    let picked = loop {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "no counters line"
        );
        assert_eq!(view.next(Duration::from_millis(20)), None);
        if let Some(line) =
            (view.counters.borrow()[n..].iter()).find(|c| c.get("pick_us").is_some())
        {
            break line.clone();
        }
    };
    assert!(picked["pick_us"].is_u64() && picked["seq"] == 1, "{picked}");

    // Frames as fast as they are taken, for a second and a half: at most four lines (one may be owed from before).
    // (First the lines still owed for the graphics card's time of the frame before are let through.)
    loop {
        let n = view.counters.borrow().len();
        assert_eq!(view.next(Duration::from_millis(700)), None);
        if view.counters.borrow().len() == n {
            break;
        }
    }
    let n = view.counters.borrow().len();
    let began = std::time::Instant::now();
    let (mut frames, mut k) = (0u32, 0u32);
    while began.elapsed() < Duration::from_millis(1500) {
        k += 1;
        let line = format!(
            r#"{{"n":{},"op":"camera","eye":[2,{},-1],"target":[2,0,2]}}"#,
            10 + k,
            3.0 + f64::from(k % 50) * 0.1
        );
        assert_eq!(
            super::answer_amid_frames(&view, &mut studio, &line)["ok"],
            true
        );
        frames += 1;
    }
    let seconds = began.elapsed().as_secs_f64();
    let lines = view.counters.borrow().len() - n;
    assert!(frames > 20, "{frames} frames");
    assert!(
        (2..=4).contains(&lines) && (lines as f64) <= seconds * 2.0 + 1.0,
        "{lines} counters lines for {frames} frames in {seconds} s"
    );
    // Each is of a later frame than the one before.
    let seqs: Vec<u64> = (view.counters.borrow()[n..].iter())
        .map(|c| c["seq"].as_u64().unwrap())
        .collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "{seqs:?}");
    let bye = super::answer_amid_frames(&view, &mut studio, r#"{"n":9000,"op":"bye"}"#);
    assert_eq!(bye["ok"], true);
}

/// The middle of `times`, in microseconds.
fn middle(mut times: Vec<u32>) -> u32 {
    times.sort_unstable();
    times[times.len() / 2]
}

/// Draws `frame` `frames` times: the last picture, the last frame's counters, the middle of the frames' own times,
/// and the middle of the graphics card's times of them (`None` when it gave none).
fn measured(
    renderer: &mut Renderer,
    frame: &Frame,
    frames: usize,
) -> (Vec<u8>, Counters, u32, Option<u32>) {
    let (mut own, mut card) = (Vec::new(), Vec::new());
    let mut last = Counters::default();
    for _ in 0..frames {
        renderer.draw_alone(frame).unwrap();
        // The card's time of this frame comes later: asked for a few times, a millisecond apart, then let go.
        for _ in 0..50 {
            let (counters, waiting) = renderer.counters();
            last = counters;
            if !waiting {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        own.push(last.frame_us);
        card.extend(last.gpu_us);
    }
    let card = (card.len() * 2 > frames).then(|| middle(card));
    (renderer.pixels().unwrap().2, last, middle(own), card)
}

/// Draws `frame` for `time`: a graphics card's driver may change a picture by itself in the first moments after a
/// map is loaded (seen: a few pixels, in the first 220 ms, with nothing left out), and a comparison of two pictures
/// must not take that for a difference. How many of the frames differed from the one before, and when the last did.
fn settled(renderer: &mut Renderer, frame: &Frame, time: Duration) -> (usize, Duration) {
    let began = std::time::Instant::now();
    let (mut changes, mut last) = (0, Duration::ZERO);
    let mut before: Option<Vec<u8>> = None;
    while began.elapsed() < time {
        renderer.draw_alone(frame).unwrap();
        let picture = renderer.pixels().unwrap().2;
        if before.is_some_and(|before| differing(&before, &picture) > 0) {
            (changes, last) = (changes + 1, began.elapsed());
        }
        before = Some(picture);
    }
    (changes, last)
}

/// The real clients named by `STUDIO_LEGACY_SAMPLES` (its `EP4`, `EP5`, `EP6`, `EP8`) and `STUDIO_NOTORIOUS_DATA`.
pub(super) fn real_clients() -> Vec<(String, std::path::PathBuf)> {
    let mut clients = Vec::new();
    if let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from) {
        for name in ["EP4", "EP5", "EP6", "EP8"] {
            clients.push((name.to_owned(), samples.join(name).join("data.sah")));
        }
    }
    if let Some(dir) = std::env::var_os("STUDIO_NOTORIOUS_DATA").map(std::path::PathBuf::from) {
        clients.push(("capture".to_owned(), dir.join("data.sah")));
    }
    clients.retain(|(_, sah)| sah.is_file());
    clients
}

/// A measurement over real clients (`STUDIO_LEGACY_SAMPLES`, `STUDIO_NOTORIOUS_DATA`; skipped without them), on the
/// graphics card: each client's first maps from above (the whole map), as the studio opens one, close to the
/// ground, and from a corner across the field; drawn with everything and with what is in view. For each: draw calls, placements drawn of those placed,
/// triangles, this process's microseconds a frame and the graphics card's, and the pixels that differ between the
/// two pictures, which must be none. Then the same map with its placements put in strips first, as sorting them
/// would: how many pixels that changes. Run it alone, in release: `--release -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement over real clients: run it alone with --release -- --ignored --nocapture"]
fn real_maps_are_measured_with_everything_drawn_and_with_what_is_in_view() {
    const FRAMES: usize = 60;
    let (width, height) = (1600u32, 900u32);
    for (name, sah) in real_clients() {
        let maps = crate::scene::Client::open(&sah).unwrap().maps();
        for &map in maps.iter().take(3) {
            let open = Open {
                source: sah.clone(),
                map,
                x: 1024.0,
                z: 1024.0,
                revision: 1,
                world: None,
            };
            let Ok((mut scene, _)) = crate::scene::load(&open) else {
                eprintln!("{name} map {map}: does not read, skipped");
                continue;
            };
            let side = scene.side as f32;
            if scene.terrain.is_none() || side < 64.0 {
                eprintln!("{name} map {map}: no field, skipped");
                continue;
            }
            let mut renderer = Renderer::new(false).unwrap();
            renderer.resize(width, height).unwrap();
            renderer.load(&scene).unwrap();
            let (mx, mz) = (side / 2.0, side / 2.0);
            let g = scene.ground(mx, mz);
            let views = [
                (
                    "whole map",
                    [mx, g + side * 0.95, mz - 1.0],
                    [mx, g, mz],
                    false,
                ),
                ("as opened", [mx, g + 120.0, mz - 160.0], [mx, g, mz], false),
                (
                    "as opened, as players",
                    [mx, g + 120.0, mz - 160.0],
                    [mx, g, mz],
                    true,
                ),
                (
                    "close",
                    [mx - 20.0, g + 12.0, mz - 30.0],
                    [mx, g + 2.0, mz],
                    false,
                ),
                // From a corner over the whole field, as players: the far end of the view lies on the map.
                (
                    "across, as players",
                    [80.0, scene.ground(80.0, 80.0) + 40.0, 80.0],
                    [mx, g, mz],
                    true,
                ),
            ];
            let (counters, _) = renderer.counters();
            eprintln!(
                "{name} map {map}: side {side}, {} models, {} placed, {} textures of {} bytes, buffers of {} bytes, {width} x {height} on {}",
                scene.models.len(),
                counters.instances,
                counters.textures,
                counters.texture_bytes,
                counters.mesh_bytes,
                renderer.adapter()
            );
            let mut pictures = Vec::new();
            {
                let (_, eye, target, as_players) = views[0];
                renderer.set_culling(false);
                let (changes, last) = settled(
                    &mut renderer,
                    &frame(eye, target, as_players),
                    Duration::from_millis(800),
                );
                eprintln!(
                    "{name} map {map}: with everything drawn, {changes} of the first frames after the load differ from \
                     the frame before, the last {last:?} after it"
                );
            }
            for (view, eye, target, as_players) in views {
                let frame = frame(eye, target, as_players);
                let mut rows = Vec::new();
                for cull in [false, true] {
                    renderer.set_culling(cull);
                    // Once to warm up, then the frames measured.
                    renderer.draw_alone(&frame).unwrap();
                    rows.push(measured(&mut renderer, &frame, FRAMES));
                }
                for (label, (_, c, own, card)) in ["everything", "in view"].iter().zip(&rows) {
                    eprintln!(
                        "{name} map {map}, {view}, {label}: {} draw calls, {} of {} placements, {} triangles, {own} us a frame, graphics card {}",
                        c.draw_calls,
                        c.instances_drawn,
                        c.instances,
                        c.triangles_drawn,
                        card.map_or("not read".to_owned(), |us| format!("{us} us")),
                    );
                }
                let changed = differing(&rows[0].0, &rows[1].0);
                eprintln!("{name} map {map}, {view}: {changed} pixels differ");
                assert_eq!(changed, 0, "{name} map {map}, {view}");
                pictures.push((view, frame, rows.swap_remove(1).0));
            }
            // What sorting the placements into cells would do to the picture: the reason they are not sorted.
            for model in &mut scene.models {
                model
                    .instances
                    .sort_by_key(|i| ((i[11] / 64.0) as i32, (i[9] / 64.0) as i32));
            }
            renderer.load(&scene).unwrap();
            settled(&mut renderer, &pictures[0].1, Duration::from_millis(800));
            for (view, frame, picture) in &pictures {
                renderer.draw_alone(frame).unwrap();
                let changed = differing(picture, &renderer.pixels().unwrap().2);
                eprintln!(
                    "{name} map {map}, {view}: {changed} pixels differ with the placements sorted into cells"
                );
            }
        }
    }
}
