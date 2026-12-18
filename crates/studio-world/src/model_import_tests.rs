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
