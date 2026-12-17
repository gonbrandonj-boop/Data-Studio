//! A .glb written from made-up models, and read again.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::read::{list, read_glb};
use super::*;
use crate::model::anim::{RotationKey, TranslationKey};
use crate::model::{Joint, Skin, math::IDENTITY};

/// A triangle with normals toward `z`, in the client's space.
pub(in crate::model::glb) fn triangle(z: f32) -> PreviewMesh {
    PreviewMesh {
        name: "mesh".into(),
        positions: vec![0.0, 2.0, 1.0, 1.0, 2.0, 1.5, 0.0, 3.0, 1.0],
        normals: [0.0, 0.0, z].repeat(3),
        uvs: vec![0.0, 0.25, 1.0, 0.5, 0.0, -2.0],
        colors: vec![],
        lightmap_uvs: vec![],
        lightmap: None,
        unlit: false,
        indices: vec![0, 1, 2],
        texture: None,
        skin: None,
    }
}

/// Two texels: one the game cuts out, one nearly clear it does not.
pub(in crate::model::glb) fn picture() -> EmbeddedImage {
    EmbeddedImage {
        width: 2,
        height: 1,
        rgba: vec![10, 20, 30, 0, 200, 100, 7, 3],
    }
}

#[test]
fn an_item_is_written_mirrored_with_its_picture_and_comes_back_as_it_was() {
    let image = picture();
    for (alpha, mode) in [(0, Some("MASK")), (1, None), (255, None)] {
        let mesh = triangle(1.0);
        let drawn = Drawn {
            mesh: &mesh,
            image: &image,
            alpha,
        };
        let bytes = item("bow", &drawn).unwrap();
        let doc = read_glb(&bytes).unwrap();
        let position = doc.floats(0, 3).unwrap();
        assert_eq!(position[..6], [0.0, 2.0, -1.0, 1.0, 2.0, -1.5]);
        assert_eq!(doc.gltf["accessors"][0]["min"], json!([0.0, 2.0, -1.5]));
        assert_eq!(doc.gltf["accessors"][0]["max"], json!([1.0, 3.0, -1.0]));
        assert_eq!(doc.gltf["nodes"][0]["name"], "bow");
        let written = doc.gltf["materials"][0].get("alphaMode");
        assert_eq!(written.and_then(Value::as_str), mode);
        // Other programs read the same picture.
        let png = image::load_from_memory(doc.image(0).unwrap()).unwrap();
        assert_eq!(png.into_rgba8().into_raw(), image.rgba);
        // `item` read it back; here only that it says what it checked.
        let made = decode(&bytes, GlbKind::Item).unwrap();
        assert_eq!(made.parts[0].mesh.indices, mesh.indices);
    }
}

#[test]
fn triangles_agree_with_their_normals_in_the_file_and_the_games_order_is_marked() {
    let image = picture();
    // The triangle's own side is toward +Z in the client's space; the mirror turns it.
    for (z, player, turned) in [
        (1.0, false, true),
        (-1.0, false, false),
        (1.0, true, true),
        (-1.0, true, true),
    ] {
        let mesh = triangle(z);
        let mut file = File::default();
        let drawn = Drawn {
            mesh: &mesh,
            image: &image,
            alpha: 1,
        };
        file.part("a", &drawn, player, None).unwrap();
        let bytes = file.finish(&[0]).unwrap();
        let doc = read_glb(&bytes).unwrap();
        let order = if turned { [0, 2, 1] } else { [0, 1, 2] };
        assert_eq!(doc.integers(3, 1).unwrap(), order, "{z} {player}");
        let mark = doc.gltf["meshes"][0].get("extras");
        assert_eq!(mark.is_some(), !turned, "{z} {player}");
    }
}

#[test]
fn one_picture_of_two_parts_is_written_once() {
    let (mesh, image, same) = (triangle(1.0), picture(), picture());
    let mut other = picture();
    other.rgba[0] = 11;
    let mut file = File::default();
    for image in [&image, &same, &other] {
        let drawn = Drawn {
            mesh: &mesh,
            image,
            alpha: 1,
        };
        file.part("a", &drawn, true, None).unwrap();
    }
    assert_eq!((file.images.len(), file.materials.len()), (2, 3));
}

#[test]
fn what_a_glb_cannot_hold_is_an_error_that_names_it() {
    let image = picture();
    type Change = fn(&mut PreviewMesh);
    let cases: [(Change, &str); 7] = [
        (
            |m| m.normals[4] = f32::NAN,
            "bow: vertex 1's normal is not a number",
        ),
        (|m| m.uvs[5] = f32::INFINITY, "vertex 2's UV"),
        (|m| m.positions[0] = f32::NAN, "vertex 0's position"),
        (|m| m.uvs.truncate(5), "every vertex needs"),
        (|m| m.indices[0] = 3, "three of the vertices"),
        (|m| m.indices.clear(), "0 indices"),
        (
            |m| {
                m.positions = vec![0.0; 65_536 * 3];
                m.normals = vec![0.0; 65_536 * 3];
                m.uvs = vec![0.0; 65_536 * 2];
            },
            "65536 vertices",
        ),
    ];
    for (change, words) in cases {
        let mut mesh = triangle(1.0);
        change(&mut mesh);
        let drawn = Drawn {
            mesh: &mesh,
            image: &image,
            alpha: 1,
        };
        let why = item("bow", &drawn).unwrap_err().to_string();
        assert!(why.contains(words), "{why}");
    }
    let mesh = triangle(1.0);
    let wide = EmbeddedImage {
        width: 2049,
        height: 1,
        rgba: vec![9; 2049 * 4],
    };
    let drawn = Drawn {
        mesh: &mesh,
        image: &wide,
        alpha: 1,
    };
    let why = item("bow", &drawn).unwrap_err().to_string();
    assert!(why.contains("2049x1 exceeds"), "{why}");
}

fn at(y: f32) -> Mat4 {
    let mut m = IDENTITY;
    m[13] = y;
    m
}

/// A clip of `bones`, each on the one before it and 2 above it.
fn clip(bones: usize, last_frame: u32) -> Animation {
    let track = |joint: usize| Track {
        joint,
        parent: joint.checked_sub(1),
        bind: at(2.0 * joint as f32),
        local_bind: at(if joint == 0 { 0.0 } else { 2.0 }),
        rotations: vec![],
        translations: vec![],
    };
    Animation {
        fps: FRAMES_PER_SECOND,
        duration_seconds: last_frame as f32 / FRAMES_PER_SECOND,
        first_frame: 0,
        last_frame,
        key_offset: 2,
        tracks: (0..bones).map(track).collect(),
    }
}

/// [`clip`], its second bone turned about Z and its first moved.
pub(in crate::model::glb) fn walk(bones: usize) -> Animation {
    let mut out = clip(bones, 20);
    let turn = |frame, angle: f32| RotationKey {
        frame,
        rotation: [0.0, 0.6 * angle.sin(), 0.8 * angle.sin(), angle.cos()],
    };
    out.tracks[1].rotations = vec![turn(-1, 0.0), turn(7, 1.2), turn(20, 2.9)];
    let moved = |frame, x| TranslationKey {
        frame,
        value: [x, 0.5, -x],
    };
    out.tracks[0].translations = vec![moved(0, 0.0), moved(20, 10.0)];
    out
}

/// [`triangle`] on two bones, its weights as a `.3DC` may hold them: in no order and not adding up to 1.
pub(in crate::model::glb) fn skinned() -> (PreviewMesh, Skeleton) {
    let mut mesh = triangle(1.0);
    mesh.skin = Some(Skin {
        joints: [0, 1, 1, 0].repeat(3),
        weights: [0.2, 0.6, 0.0, 0.0].repeat(3),
    });
    let joint = |b: usize| Joint {
        name: b.to_string(),
        parent: None,
        inverse_bind: at(-2.0 * b as f32),
    };
    let joints = vec![joint(0), joint(1)];
    (mesh, Skeleton { joints })
}

#[test]
fn a_whole_model_comes_back_with_its_weights_bones_and_clips() {
    let ((mesh, palette), image) = (skinned(), picture());
    let part = || {
        (
            Drawn {
                mesh: &mesh,
                image: &image,
                alpha: 0,
            },
            &palette,
        )
    };
    // The walk has a bone the idle clip lacks; it rests where the walk starts.
    let (idle, walk) = (clip(2, 7), walk(3));
    let clips = [("idle", &idle), ("walk", &walk)];
    let bytes = model(GlbKind::Entity, &idle, &[part(), part()], &clips).unwrap();
    let made = decode(&bytes, GlbKind::Entity).unwrap();
    assert_eq!((made.parts.len(), made.bones.len()), (2, 3));
    let skin = made.parts[1].mesh.skin.as_ref().unwrap();
    assert_eq!(skin.joints[..4], [1, 0, 0, 0]);
    let weights = [0.75, 0.25, 0.0, 0.0];
    let near = |(a, b): (&f32, f32)| (a - b).abs() < 1e-6;
    assert!(skin.weights.iter().zip(weights.repeat(3)).all(near));
    let lasts: Vec<_> = (made.clips.iter())
        .map(|c| (c.name.as_str(), c.animation.last_frame))
        .collect();
    // A clip that moves nothing keeps its length.
    assert_eq!(lasts, [("idle", 7), ("walk", 20)]);
    let doc = read_glb(&bytes).unwrap();
    let channels = |clip: usize| list(&doc.gltf["animations"][clip], "channels").len();
    assert_eq!((channels(0), channels(1)), (1, 2));
    // A frame between the keys, as the game plays it.
    let (is, was) = (
        sample_frame(&made.clips[1].animation, 13.0),
        sample_frame(&walk, 13.0),
    );
    assert!((was.joints[2].global[12] - was.joints[0].global[12]).abs() > 0.5);
    check_pose("walk", &is, &was).unwrap();
}

#[test]
fn a_worn_part_and_a_clip_alone_name_their_bones() {
    let ((mesh, palette), image) = (skinned(), picture());
    let drawn = Drawn {
        mesh: &mesh,
        image: &image,
        alpha: 1,
    };
    // A bone no vertex names may be missing from the body.
    let mut palette = palette;
    palette
        .joints
        .extend([palette.joints[1].clone(), palette.joints[1].clone()]);
    let idle = walk(3);
    for skeleton in [&idle, &standing(&palette)] {
        let bytes = model(GlbKind::Part, skeleton, &[(drawn, &palette)], &[]).unwrap();
        let made = decode(&bytes, GlbKind::Part).unwrap();
        assert_eq!(made.bones.len(), skeleton.tracks.len());
    }
    let bytes = model(GlbKind::Clip, &idle, &[], &[("motion", &idle)]).unwrap();
    let made = decode(&bytes, GlbKind::Clip).unwrap();
    assert_eq!(made.clips[0].animation.last_frame, 20);
    assert_eq!(read_glb(&bytes).unwrap().gltf["nodes"][3]["name"], "bone2");
}

#[test]
fn a_model_the_game_or_a_glb_cannot_play_is_an_error_that_says_why() {
    let ((mesh, palette), image) = (skinned(), picture());
    let drawn = Drawn {
        mesh: &mesh,
        image: &image,
        alpha: 1,
    };
    let why = |walk: &Animation, mesh: &PreviewMesh| {
        let part = (Drawn { mesh, ..drawn }, &palette);
        let idle = clip(2, 0);
        let clips = [("idle", &idle), ("walk", walk)];
        let made = model(GlbKind::Entity, &idle, &[part], &clips);
        made.unwrap_err().to_string()
    };
    let changed = |change: fn(&mut Animation)| {
        let mut walk = walk(2);
        change(&mut walk);
        why(&walk, &mesh)
    };
    let said = changed(|w| w.tracks[1].parent = None);
    assert!(
        said.contains("walk: bone 1 hangs from another bone"),
        "{said}"
    );
    let said = changed(|w| w.tracks.truncate(1));
    assert!(said.contains("moves only 1"), "{said}");
    let said = changed(|w| w.tracks[0].translations[1].value[0] = f32::NAN);
    assert!(
        said.contains("walk: bone 0 at frame 0 is flat or not a number"),
        "{said}"
    );
    let said = changed(|w| w.last_frame = 1_000_000);
    assert!(said.contains("more than 1000000 keys"), "{said}");
    // Far before its first key the game blends two near turns off unit length, which scales the bone.
    let said = changed(|w| {
        let key = |frame, y: f32| RotationKey {
            frame,
            rotation: [0.0, y, 0.0, 1.0],
        };
        w.tracks[1].rotations = vec![key(1000, 0.0), key(1001, 0.002)];
        w.last_frame = 1001;
    });
    assert!(
        said.contains("turns and moves but does not scale"),
        "{said}"
    );

    let mut none = mesh.clone();
    none.skin.as_mut().unwrap().weights[4..8].fill(0.0);
    let said = why(&walk(2), &none);
    assert!(said.contains("vertex 1 has no skin weight"), "{said}");
    let mut no_number = mesh.clone();
    no_number.skin.as_mut().unwrap().weights[5] = f32::NAN;
    let said = why(&walk(2), &no_number);
    assert!(said.contains("vertex 1's weight is not a number"), "{said}");
}

#[test]
fn weights_and_normals_are_written_as_gltf_asks_and_the_client_uses_them() {
    let ((mut mesh, palette), image) = (skinned(), picture());
    // Four weights: the client uses the three largest, divided by their sum. The last has none to its bone.
    let skin = mesh.skin.as_mut().unwrap();
    skin.joints[..4].copy_from_slice(&[0, 1, 0, 1]);
    skin.weights[..4].copy_from_slice(&[0.1, 0.4, 0.2, 0.2]);
    mesh.normals = vec![0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 3.0, 4.0];
    let mut file = File::default();
    let drawn = Drawn {
        mesh: &mesh,
        image: &image,
        alpha: 1,
    };
    file.part("a", &drawn, true, Some(0)).unwrap();
    let bytes = file.finish(&[0]).unwrap();
    let doc = read_glb(&bytes).unwrap();
    let of = |name: &str| doc.gltf["meshes"][0]["primitives"][0]["attributes"][name].as_u64();
    let [normals, joints, weights] =
        ["NORMAL", "JOINTS_0", "WEIGHTS_0"].map(|n| of(n).unwrap() as usize);
    // A normal without a direction points up.
    assert_eq!(
        doc.floats(normals, 3).unwrap(),
        [0.0, 0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.6, -0.8]
    );
    assert_eq!(
        doc.integers(joints, 4).unwrap()[..8],
        [1, 0, 1, 0, 1, 0, 0, 0]
    );
    let wanted = [0.5, 0.25, 0.25, 0.0, 0.75, 0.25, 0.0, 0.0];
    let found = doc.floats(weights, 4).unwrap();
    assert!(
        found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-6),
        "{found:?}"
    );

    let first = |mesh: &PreviewMesh| influences("a", mesh.skin.as_ref().unwrap()).unwrap();
    mesh.skin.as_mut().unwrap().weights[8] = -1e-7;
    assert_eq!(first(&mesh).weights[8..], [1.0, 0.0, 0.0, 0.0]);
    mesh.skin.as_mut().unwrap().weights[9] = -0.1;
    let drawn = Drawn {
        mesh: &mesh,
        image: &image,
        alpha: 1,
    };
    let made = model(
        GlbKind::Part,
        &standing(&palette),
        &[(drawn, &palette)],
        &[],
    );
    let why = made.unwrap_err().to_string();
    assert!(why.contains("vertex 2 has a weight below 0"), "{why}");
}

#[test]
fn a_part_that_comes_back_on_another_bone_or_elsewhere_in_a_clip_is_refused() {
    let ((mesh, palette), image) = (skinned(), picture());
    let drawn = Drawn {
        mesh: &mesh,
        image: &image,
        alpha: 1,
    };
    let walk = walk(2);
    let clips = [("walk", &walk)];
    let bytes = model(GlbKind::Entity, &walk, &[(drawn, &palette)], &clips).unwrap();
    let mut made = decode(&bytes, GlbKind::Entity).unwrap();
    check_part("a", &made.parts[0], &drawn).unwrap();
    let pose = sample_frame(&walk, 20.0);
    let stand = |part: &GlbPart, is: &Pose| check_stand("a", (part, is), (&mesh, &palette, &pose));
    stand(&made.parts[0], &pose).unwrap();
    let mut other = pose.clone();
    other.joints[1].global[12] = f32::NAN;
    assert!(stand(&made.parts[0], &other).is_err());
    assert!(check_pose("walk", &other, &pose).is_err());
    // NaN among numbers that are near, first and last.
    other.joints[1].global = pose.joints[1].global;
    other.joints[0].global[0] = f32::NAN;
    assert!(check_pose("walk", &other, &pose).is_err());

    let skin = made.parts[0].mesh.skin.as_mut().unwrap();
    skin.joints.swap(0, 1);
    assert!(check_part("a", &made.parts[0], &drawn).is_err());
    let skin = made.parts[0].mesh.skin.as_mut().unwrap();
    skin.joints.swap(0, 1);
    skin.weights[0] += 0.001;
    assert!(check_part("a", &made.parts[0], &drawn).is_err());
}

#[test]
fn a_long_clip_is_written_in_seconds_and_one_of_too_many_keys_is_refused() {
    let key = |frame: i32| RotationKey {
        frame,
        rotation: [
            0.0,
            (frame as f32 * 1e-6).sin(),
            0.0,
            (frame as f32 * 1e-6).cos(),
        ],
    };
    let mut long = clip(1, 400_000);
    long.tracks[0].rotations = (0..=400_000).map(key).collect();
    let start = std::time::Instant::now();
    model(GlbKind::Clip, &long, &[], &[("motion", &long)]).unwrap();
    // Read key by key for each frame, it would take hours.
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());

    // Every bone under the limit, its turns and moves together past it.
    let mut many = walk(2);
    many.last_frame = 400_000;
    many.tracks[0].rotations = vec![key(0), key(400_000)];
    let why = model(GlbKind::Clip, &many, &[], &[("motion", &many)]);
    let why = why.unwrap_err().to_string();
    assert!(
        why.contains("3 moving parts of bones over 400001 frames"),
        "{why}"
    );
}

/// Though the two agree: a broken file's number, not a place.
#[test]
fn a_bone_beyond_every_world_is_refused() {
    let pose = |x: f32| {
        let mut animation = standing(&Skeleton {
            joints: vec![Joint {
                name: String::new(),
                parent: None,
                inverse_bind: IDENTITY,
            }],
        });
        animation.tracks[0].bind[12] = x;
        animation.tracks[0].local_bind[12] = x;
        sample_frame(&animation, 0.0)
    };
    check_pose("walk", &pose(2e6), &pose(2e6)).unwrap();
    for x in [1e10, 1e30, f32::INFINITY, f32::NAN] {
        assert!(check_pose("walk", &pose(x), &pose(x)).is_err(), "{x}");
    }
}
