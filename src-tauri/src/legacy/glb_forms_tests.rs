//! A model goes out as a `.gltf`, an `.fbx` or an `.obj` with the files that kind keeps beside itself, all new or
//! none; and what goes out comes back by "Replace from a model file" as it does from the `.glb`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

const SWORD: &str = r"Item\3DO\sword.3DO";
const SKIN: &str = r"Item\DDS\sword.dds";

/// The names in `folder`, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

/// A mesh's triangles, each as its three points to the thousandth, the points of one in a fixed order: a kind of
/// file that does not keep the game's own order of a triangle's corners gives them back turned, and says so.
fn triangles(reader: Reader, bytes: &[u8]) -> Vec<[[i32; 3]; 3]> {
    let read = read(reader, bytes, false, 0).unwrap();
    let mesh = &read.model.meshes[0];
    let point = |i: u32| {
        let at = i as usize * 3;
        [0, 1, 2].map(|c| (mesh.positions[at + c] * 1000.0).round() as i32)
    };
    (mesh.indices.as_chunks::<3>().0.iter())
        .map(|t| {
            let mut corners = t.map(point);
            corners.sort_unstable();
            corners
        })
        .collect()
}

#[test]
fn a_creature_goes_out_as_a_gltf_or_an_fbx_with_its_files_beside_it_and_comes_back() {
    for form in [ModelForm::Gltf, ModelForm::Fbx] {
        let ending = form.ending();
        let from = Open::new(&files(RED, 5.0));
        let of = from.row(MON, "records", 0);
        let out = from.dir.path().join("out");

        // A dry run says the files and writes none.
        let dry = from.export_as(&of, None, form).unwrap();
        assert_eq!(dry.name, format!("body.{ending}"));
        assert_eq!(dry.files[0], format!("body.{ending}"));
        assert!(dry.files.len() > 1, "{:?}", dry.files);
        // A name of another ending is refused before anything is made.
        let why = from.export_as(&of, Some(&out.join("mob.glb")), form);
        let why = why.unwrap_err().message;
        assert!(why.contains(&format!("ending .{ending}")), "{why}");
        assert!(!out.exists());

        let target = out.join(format!("mob.{ending}"));
        let made = from.export_as(&of, Some(&target), form).unwrap();
        assert_eq!(made.files[0], format!("mob.{ending}"));
        assert!(made.files.iter().all(|f| f.starts_with("mob")));
        assert_eq!(names(&out), sorted(made.files.clone()));
        // What the kind cannot hold is said: nothing for a .gltf, which is the .glb in other files.
        match form {
            ModelForm::Gltf => assert_eq!(made.lost, dry.lost),
            _ => assert!(
                made.lost.iter().any(|l| l.contains("start pose")),
                "{:?}",
                made.lost
            ),
        }

        // With a file of its name in the way, even one beside the chosen file, nothing at all is written.
        std::fs::remove_file(&target).unwrap();
        let left = names(&out);
        let why = from.export_as(&of, Some(&target), form);
        let why = why.unwrap_err().message;
        assert!(why.contains("is there already"), "{why}");
        assert_eq!(names(&out), left);
        let target = out.join("again").join(format!("mob.{ending}"));
        from.export_as(&of, Some(&target), form).unwrap();

        // Back into another client: its picture, its clip and its mesh are the first client's.
        let to = Open::new(&files(BLUE, 2.0));
        let of = to.row(MON, "records", 0);
        let before = [PICTURE, IDLE, BODY].map(|p| to.now(p));
        let dry = to.replace(&of, &target, false, None).unwrap();
        assert!(
            dry.files.contains(&PICTURE.to_owned()) && dry.files.contains(&IDLE.to_owned()),
            "{dry:?}"
        );
        // Nothing of the file is passed over on the way back: what an .fbx drops was said when it was written.
        assert!(dry.lost.is_empty(), "{ending}: {:?}", dry.lost);
        assert_eq!([PICTURE, IDLE, BODY].map(|p| to.now(p)), before);
        to.replace(&of, &target, false, Some(&dry.base)).unwrap();
        let is = to_original::embedded(&to.now(PICTURE), "dds").unwrap();
        assert!(is.rgba[0] > 240 && is.rgba[2] < 10, "{:?}", &is.rgba[..4]);
        assert!((to.moved(IDLE, 4.0) - 5.0).abs() < 1e-3, "{ending}");
        assert_eq!(
            triangles(Reader::Character, &to.now(BODY)),
            triangles(Reader::Character, &from.now(BODY)),
            "{ending}"
        );
        let last = kept(&to.state, to.id).changes.last().unwrap().id;
        undo(&to.state, to.id, last).unwrap();
        assert_eq!([PICTURE, IDLE, BODY].map(|p| to.now(p)), before);
    }
}

#[test]
fn an_item_goes_out_as_an_obj_and_comes_back_and_a_creature_is_told_what_an_obj_drops() {
    let from = Open::new(&files(RED, 5.0));
    let of = from.file(SWORD);
    let target = from.dir.path().join("out").join("blade.obj");
    let made = from.export_as(&of, Some(&target), ModelForm::Obj).unwrap();
    assert_eq!(made.files, ["blade.obj", "blade.mtl", "blade_0.png"]);
    assert_eq!(names(target.parent().unwrap()), sorted(made.files.clone()));

    let to = Open::new(&files(BLUE, 5.0));
    let of = to.file(SWORD);
    let dry = to.replace(&of, &target, false, None).unwrap();
    assert!(dry.files.contains(&SKIN.to_owned()), "{dry:?}");
    to.replace(&of, &target, false, Some(&dry.base)).unwrap();
    let is = to_original::embedded(&to.now(SKIN), "dds").unwrap();
    assert!(is.rgba[0] > 240 && is.rgba[2] < 10, "{:?}", &is.rgba[..4]);
    assert_eq!(
        triangles(Reader::Item, &to.now(SWORD)),
        triangles(Reader::Item, &from.now(SWORD))
    );

    // A creature has bones and clips: the dry run names them as not kept, before any file is chosen.
    let dry = from.export_as(&from.row(MON, "records", 0), None, ModelForm::Obj);
    let lost = dry.unwrap().lost;
    assert!(lost.iter().any(|l| l.contains("bones")), "{lost:?}");
    assert!(lost.iter().any(|l| l.contains("Every clip")), "{lost:?}");
    // A clip alone has no mesh, and an .obj holds nothing else.
    let why = from.export_as(&from.file(IDLE), None, ModelForm::Obj);
    assert!(why.unwrap_err().message.contains("no mesh"));
}
