#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::legacy::{Reader, read};
use studio_formats::model::PreviewMesh;
use studio_formats::model::glb::write::{Drawn, item};
use studio_formats::model::texture_ref::EmbeddedImage;

use super::*;

fn triangle() -> PreviewMesh {
    PreviewMesh {
        name: "mesh".into(),
        positions: vec![0.0, 2.0, 1.0, 1.0, 2.0, 1.5, 0.0, 3.0, 1.0],
        normals: [0.0, 0.0, 1.0].repeat(3),
        uvs: vec![0.0, 0.25, 1.0, 0.5, 0.0, 1.0],
        colors: vec![],
        lightmap_uvs: vec![],
        lightmap: None,
        unlit: false,
        indices: vec![0, 1, 2],
        texture: None,
        skin: None,
    }
}

fn picture(side: u32) -> EmbeddedImage {
    EmbeddedImage {
        width: side,
        height: side,
        rgba: [200, 100, 7, 255].repeat((side * side) as usize),
    }
}

fn glb(side: u32) -> Vec<u8> {
    let (mesh, image) = (triangle(), picture(side));
    item(
        "rock",
        &Drawn {
            mesh: &mesh,
            image: &image,
            alpha: 1,
        },
    )
    .unwrap()
}

#[test]
fn a_glb_becomes_a_smod_both_episodes_read_and_its_picture() {
    let made = static_model(&glb(4), "rock").unwrap();
    assert_eq!((made.vertices, made.triangles), (3, 1));
    for episode8 in [false, true] {
        let opened = read(Reader::Static, &made.smod, episode8, 0).unwrap();
        assert_eq!(opened.model.meshes.len(), 1);
        assert_eq!(opened.model.meshes[0].indices, vec![0, 1, 2]);
        assert_eq!(opened.model.textures[0].name, "rock.dds");
        // The name is held as the clients' models hold theirs, a NUL after it, so the writer can rename it.
        let shape = studio_formats::legacy::smod_write::shape(&made.smod).unwrap();
        assert!(shape.meshes[0].texture_can_change);
        assert_eq!(shape.meshes[0].texture, b"rock.dds");
        assert!(
            opened
                .model
                .notes
                .iter()
                .any(|n| n.contains("1 collision meshes"))
        );
    }
    assert_eq!(&made.texture[..4], b"DDS ");
    // A picture whose sides are not whole blocks is kept 32-bit.
    assert_eq!(
        &static_model(&glb(2), "rock").unwrap().texture[..4],
        b"DDS "
    );
}

#[test]
fn a_model_over_the_games_limits_is_refused_with_every_reason() {
    let mut mesh = triangle();
    mesh.positions[0] = 2_000_000.0;
    let n = 300_000;
    mesh.indices = vec![0; n * 3];
    let over = over_limits(&mesh, &picture(4));
    assert_eq!(over.len(), 2, "{over:?}");
    assert!(over[0].contains("twice with the collision"));
    assert!(over[1].contains("1000000"));
    let wide = EmbeddedImage {
        width: 20_000,
        height: 1,
        rgba: vec![],
    };
    assert!(over_limits(&triangle(), &wide)[0].contains("The picture, 20000 x 1"));
}

#[test]
fn a_name_the_files_cannot_take_or_a_file_that_is_no_glb_is_refused() {
    assert!(static_model(&glb(4), "my rock").is_err());
    assert!(static_model(&glb(4), "").is_err());
    let refused = static_model(b"not a glb", "rock").unwrap_err();
    assert_eq!(refused.len(), 1);
}

fn obj_fixtures() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../studio-art/tests/fixtures/obj")
}

fn obj_model(file: &str, name: &str) -> Result<StaticModel, Vec<String>> {
    let bytes = std::fs::read(obj_fixtures().join(file)).unwrap();
    static_model_obj(&bytes, name, &mut |p: &str| {
        std::fs::read(obj_fixtures().join(p))
    })
}

#[test]
fn an_obj_with_its_mtl_and_picture_becomes_a_smod_both_episodes_read() {
    let made = obj_model("quad.obj", "quad").unwrap();
    assert_eq!((made.vertices, made.triangles), (4, 2));
    for episode8 in [false, true] {
        let opened = read(Reader::Static, &made.smod, episode8, 0).unwrap();
        assert_eq!(opened.model.meshes.len(), 1);
        // The quad's two triangles, turned back for the client's winding (the reader keeps vertices in first use).
        let mesh = &opened.model.meshes[0];
        let corner = |i: u32| {
            [
                mesh.positions[i as usize * 3],
                mesh.positions[i as usize * 3 + 1],
            ]
        };
        let corners: Vec<[f32; 2]> = mesh.indices.iter().map(|&i| corner(i)).collect();
        assert_eq!(
            corners,
            [
                [0.0, 0.0],
                [1.0, 1.0],
                [1.0, 0.0],
                [0.0, 0.0],
                [0.0, 1.0],
                [1.0, 1.0]
            ]
        );
        assert_eq!(opened.model.textures[0].name, "quad.dds");
    }
    assert_eq!(&made.texture[..4], b"DDS ");
}

/// What the file does not give is written as a plain value, and each such value is said: nothing made up goes
/// into a client's file in silence.
#[test]
fn what_the_file_does_not_give_is_written_plain_and_said() {
    let says = |made: &StaticModel, text: &str| made.notes.iter().any(|n| n.contains(text));
    let whole = made_of(&triangle(), &picture(4), "rock", vec![]).unwrap();
    assert!(!says(&whole, "no normal"), "{:?}", whole.notes);
    assert!(!says(&whole, "no place on the picture"));
    assert!(says(&whole, "no vertex colours"), "{:?}", whole.notes);
    assert!(says(&whole, "collision is the drawn mesh"));
    let bare = PreviewMesh {
        normals: vec![],
        uvs: vec![],
        ..triangle()
    };
    let made = made_of(&bare, &picture(4), "rock", vec!["kept".to_owned()]).unwrap();
    assert!(says(&made, "kept"), "the notes given are kept");
    assert!(says(&made, "no normal for 3 of its 3"), "{:?}", made.notes);
    assert!(says(&made, "(0, 1, 0)"));
    assert!(says(&made, "no place on the picture for 3 of its 3"));
    let coloured = PreviewMesh {
        colors: vec![0xFF00_00FF; 3],
        ..triangle()
    };
    let made = made_of(&coloured, &picture(4), "rock", vec![]).unwrap();
    assert!(!says(&made, "no vertex colours"), "{:?}", made.notes);
    // What was written is what was said: up for the normals, the picture's corner for the places.
    let opened = read(Reader::Static, &whole.smod, false, 0).unwrap();
    assert_eq!(opened.model.meshes[0].normals, [0.0, 0.0, 1.0].repeat(3));
    let bare = made_of(&bare, &picture(4), "rock", vec![]).unwrap();
    let opened = read(Reader::Static, &bare.smod, false, 0).unwrap();
    assert_eq!(opened.model.meshes[0].normals, [0.0, 1.0, 0.0].repeat(3));
    assert_eq!(opened.model.meshes[0].uvs, [0.0, 0.0].repeat(3));
}

#[test]
fn an_objs_groups_become_one_mesh_and_its_notes_are_kept() {
    let made = obj_model("negative.obj", "two").unwrap();
    assert_eq!((made.vertices, made.triangles), (7, 3));
    let made = obj_model("missing_mtl.obj", "bare").unwrap();
    assert!(made.notes.iter().any(|n| n.contains("gone.mtl")));
}

#[test]
fn an_objs_two_pictures_are_packed_into_one_and_its_uvs_moved_into_their_cells() {
    let made = obj_model("two.obj", "two").unwrap();
    assert_eq!((made.vertices, made.triangles), (8, 4));
    // Cells of 8 + 8 and 16 + 8 by 16: two shelves in 32 x 32. The DDS header's height, then width.
    let side = |at: usize| u32::from_le_bytes(made.texture[at..at + 4].try_into().unwrap());
    assert_eq!((side(12), side(16)), (32, 32));
    assert!(
        made.notes.iter().any(|n| n.contains("2 pictures")),
        "{:?}",
        made.notes
    );
    let opened = read(Reader::Static, &made.smod, false, 0).unwrap();
    let mesh = &opened.model.meshes[0];
    // Each quad's UVs, by the x of its positions: the red one left, the blue one right.
    let cell = |left: bool| {
        let uvs: Vec<[f32; 2]> = (0..mesh.positions.len() / 3)
            .filter(|&v| (mesh.positions[v * 3] < 1.5) == left)
            .map(|v| [mesh.uvs[v * 2], mesh.uvs[v * 2 + 1]])
            .collect();
        let low = |k: usize| uvs.iter().map(|uv| uv[k]).fold(f32::MAX, f32::min);
        let high = |k: usize| uvs.iter().map(|uv| uv[k]).fold(f32::MIN, f32::max);
        [low(0), low(1), high(0), high(1)].map(|x| x * 32.0)
    };
    assert_eq!(cell(true), [4.0, 4.0, 12.0, 12.0]);
    assert_eq!(cell(false), [4.0, 20.0, 20.0, 28.0]);
}

#[test]
fn an_obj_with_a_malformed_line_or_a_repeat_under_a_pixel_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("m.mtl"),
        "newmtl a\nKd 1 0 0\nnewmtl b\nKd 0 1 0\n",
    )
    .unwrap();
    let obj = |repeats: u32| {
        format!(
            "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt {repeats} 0\nvt 0 1\ng floor\nusemtl a\nf 1/1 2/2 3/3\ng wall\nusemtl b\nf 1/1 3/3 2/1\n"
        )
    };
    let mut open = |p: &str| std::fs::read(dir.path().join(p));
    // Nine repeats are baked into the picture.
    let made = static_model_obj(obj(9).as_bytes(), "two", &mut open).unwrap();
    assert_eq!(made.triangles, 2);
    // Five thousand would be under a pixel each.
    let why = static_model_obj(obj(5000).as_bytes(), "two", &mut open).unwrap_err();
    assert!(
        why[0].contains("floor/a") && why[0].contains("5000 times") && why[0].contains("1 pixel"),
        "{why:?}"
    );
    let why = obj_model("malformed.obj", "bad").unwrap_err();
    assert!(why[0].contains("line 3"), "{why:?}");
}
