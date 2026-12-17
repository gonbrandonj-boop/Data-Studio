//! A `.3DC` and a `.3DO` written from the model their readers give, on synthetic files.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::tests::W;
use super::*;

const CORNERS: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];

/// A one-triangle 444 mesh of two bones.
fn mesh_444() -> Vec<u8> {
    let mut w = W::default();
    w.i32(444).u32(2).f(&[0.5; 32]).u32(3);
    for p in CORNERS {
        w.f(&p).f(&[0.5, 0.25, 0.25]).u32(0x0000_0101);
        w.f(&[0.0, 0.0, -1.0, 0.5, 1.0]);
    }
    w.u32(1).u16s(&[0, 1, 2]);
    w.0
}

/// A one-triangle item mesh named `bow` of one frame.
fn mesh_3do() -> Vec<u8> {
    let mut w = W::default();
    w.u32(4).raw(b"bow\0").u32(3);
    for p in CORNERS {
        w.f(&p).f(&[0.0, 1.0, 0.0, 0.5, 0.5]);
    }
    w.u32(1).u16s(&[0, 1, 2]).i32(30).u32(1).i32(7);
    for p in CORNERS {
        w.f(&p).f(&[0.0, 1.0, 0.0]);
    }
    w.0
}

fn model(reader: Reader, bytes: &[u8]) -> PreviewModel {
    read(reader, bytes, false, 0).unwrap().model
}

#[test]
fn a_character_mesh_and_an_item_mesh_are_written_as_they_were() {
    let bytes = mesh_444();
    assert_eq!(character(&model(Reader::Character, &bytes)).unwrap(), bytes);
    let bytes = mesh_3do();
    assert_eq!(item(&model(Reader::Item, &bytes), b"bow\0").unwrap(), bytes);
}

/// A change to the mesh, and words of the refusal it meets.
type Case = (fn(&mut PreviewModel), &'static str);

#[test]
fn what_the_file_cannot_hold_or_the_client_refuses_is_an_error() {
    let base = model(Reader::Character, &mesh_444());
    let refused = |change: fn(&mut PreviewModel)| {
        let mut m = base.clone();
        change(&mut m);
        character(&m).unwrap_err().to_string()
    };
    let cases: [Case; 9] = [
        (|m| m.meshes.push(m.meshes[0].clone()), "one mesh, not 2"),
        (|m| m.meshes.clear(), "one mesh, not 0"),
        (|m| m.skeleton = None, "needs bones and weights"),
        (
            |m| m.meshes[0].uvs.truncate(4),
            "needs a position, a normal and a UV",
        ),
        (
            |m| m.meshes[0].skin.as_mut().unwrap().joints.truncate(8),
            "needs its bones and weights",
        ),
        (
            |m| m.meshes[0].skin.as_mut().unwrap().weights[7] = 0.1,
            "Vertex 1 has a fourth weight",
        ),
        (
            |m| m.meshes[0].skin.as_mut().unwrap().joints[0] = 256,
            "names bone 256",
        ),
        (|m| m.meshes[0].indices[0] = 70_000, "past 65,535"),
        // The client's own words, by its reader.
        (|m| m.meshes[0].indices[0] = 3, "missing vertex"),
    ];
    for (change, words) in cases {
        let why = refused(change);
        assert!(why.contains(words), "{why}");
    }
    let mut bow = model(Reader::Item, &mesh_3do());
    assert!(item(&bow, b"a\\b").is_err());
    bow.vertex_animation.as_mut().unwrap().frames[0]
        .normals
        .pop();
    assert!(
        item(&bow, b"")
            .unwrap_err()
            .to_string()
            .contains("Every frame")
    );
}

#[test]
fn a_file_read_as_another_mesh_is_refused() {
    let (body, bow) = (mesh_444(), mesh_3do());
    let refused = |reader, bytes: &[u8], change: fn(&mut PreviewModel)| {
        let mut other = model(reader, bytes);
        assert_eq!(checked(reader, bytes.to_vec(), &other).unwrap(), bytes);
        change(&mut other);
        let why = checked(reader, bytes.to_vec(), &other).unwrap_err();
        assert!(why.to_string().contains("as it is"), "{why}");
    };
    refused(Reader::Character, &body, |m| m.meshes[0].indices.swap(0, 1));
    refused(Reader::Character, &body, |m| m.meshes[0].indices.clear());
    refused(Reader::Character, &body, |m| {
        m.skeleton.as_mut().unwrap().joints.pop();
    });
    refused(Reader::Character, &body, |m| {
        let mesh = &mut m.meshes[0];
        mesh.positions.extend([0.0; 3]);
        mesh.normals.extend([0.0; 3]);
        mesh.uvs.extend([0.0; 2]);
    });
    refused(Reader::Item, &bow, |m| m.vertex_animation = None);
    for (reader, bytes) in [(Reader::Character, &body), (Reader::Item, &bow)] {
        refused(reader, bytes, |m| m.meshes[0].positions[4] += 0.001);
        refused(reader, bytes, |m| m.meshes[0].normals[4] = f32::NAN);
        refused(reader, bytes, |m| m.meshes[0].uvs[4] += 0.001);
    }
    refused(Reader::Character, &body, |m| {
        m.meshes[0].skin.as_mut().unwrap().weights[1] += 0.001;
    });
    refused(Reader::Character, &body, |m| {
        m.meshes[0].skin.as_mut().unwrap().joints[1] = 0;
    });
    refused(Reader::Character, &body, |m| {
        m.skeleton.as_mut().unwrap().joints[1].inverse_bind[3] += 0.001;
    });
    refused(Reader::Item, &bow, |m| {
        m.vertex_animation.as_mut().unwrap().frames[0].positions[4] += 0.001;
    });
    refused(Reader::Item, &bow, |m| {
        m.vertex_animation.as_mut().unwrap().frames[0].key += 1;
    });
}
