//! Measured (`STUDIO_LEGACY_SAMPLES`): what a map page would need to draw an old client's things. Every `.wld`
//! of four real clients (Episodes 4, 5, 6 and 8) is read from its `data.saf` into memory by the world reader (its client's environment
//! rule first, then the other). For each it counts the model kinds its placement lists name (by extension, names and
//! rows), and a dungeon's layout. Each model a row uses is looked for in the client where the list's folder puts it
//! (`<folder>\<name>`), else by its file name anywhere.
//! Each model found is read by the mesh reader its
//! path gives, and its meshes are counted: triangles, UVs, normals, colours, a
//! texture slot, a lightmap and its UVs, bones and frames. Each texture they name is looked for at its path and read
//! as the texture viewer reads it; each dungeon lightmap at `<dir>\<base>\<base>_L<n>.dds`. Sizes are summed. Counts
//! are printed. Nothing is written. Ignored unless asked
//! for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use super::super::real_tests::{CLIENTS, listing, samples};
use super::super::{Reader, read, reader_of};
use super::read_wld;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::texture::import::{Stored, read_image};
use crate::texture::legacy_read::client_alpha;
use crate::texture::legacy_write::Own;
use crate::world::scene::PLACEMENT_LISTS;

type Counts = BTreeMap<String, usize>;

fn add(c: &mut Counts, key: impl Into<String>, n: usize) {
    *c.entry(key.into()).or_default() += n;
}

fn most(c: &mut Counts, key: &str, n: usize) {
    let v = c.entry(key.to_owned()).or_default();
    *v = (*v).max(n);
}

/// A name's extension in lower case with its dot; "(none)" without one.
fn ext(name: &str) -> String {
    let file = name.rsplit('\\').next().unwrap_or(name);
    file.rsplit_once('.').map_or("(none)".to_owned(), |(_, e)| {
        format!(".{}", e.to_ascii_lowercase())
    })
}

/// The client's files by path in lower case (a leading `data\` taken off, as `legacy_models::find` also looks there),
/// and by file name.
struct Client {
    saf: Saf,
    episode8: bool,
    files: HashMap<String, (u64, u32)>,
    by_file: HashMap<String, Vec<String>>,
    worlds: Vec<(String, u64, u32)>,
}

impl Client {
    fn open(dir: &Path) -> Self {
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let mut c = Client {
            saf: Saf::open(&dir.join("data.saf")).unwrap(),
            episode8: index.version == 1,
            files: HashMap::new(),
            by_file: HashMap::new(),
            worlds: Vec::new(),
        };
        for (path, f) in index.files() {
            let path = decode_ansi(&path).to_ascii_lowercase();
            let path = path.strip_prefix("data\\").unwrap_or(&path).to_owned();
            if path.ends_with(".wld") {
                c.worlds.push((path.clone(), f.offset, f.size));
            }
            let file = path.rsplit('\\').next().unwrap_or(&path).to_owned();
            c.by_file.entry(file).or_default().push(path.clone());
            c.files.insert(path, (f.offset, f.size));
        }
        c
    }

    fn bytes(&self, path: &str) -> Option<Vec<u8>> {
        let &(offset, size) = self.files.get(&path.to_ascii_lowercase())?;
        Some(self.saf.read(offset, size).unwrap())
    }
}

/// What a client's maps name: per model (`<folder>\<name>`, lower case) the kind of list it is in.
#[derive(Default)]
struct Named {
    models: BTreeMap<String, &'static str>,
}

fn maps(c: &Client, out: &mut Counts, named: &mut Named) {
    for (_, offset, size) in &c.worlds {
        let bytes = c.saf.read(*offset, *size).unwrap();
        let Ok(world) = read_wld(&bytes, c.episode8).or_else(|_| read_wld(&bytes, !c.episode8))
        else {
            add(out, "wld refused", 1);
            continue;
        };
        add(
            out,
            if world.field {
                "wld field"
            } else {
                "wld dungeon"
            },
            1,
        );
        let mut here = BTreeSet::new();
        let mut rows = 0;
        if !world.field {
            let layout = decode_ansi(&world.layout);
            add(out, format!("layout {}", ext(&layout)), 1);
            let model = format!("{}\\{layout}", PLACEMENT_LISTS[6].folder).to_ascii_lowercase();
            here.insert(model.clone());
            named.models.insert(model, "layout");
        }
        for (k, list) in world.placements.iter().enumerate() {
            for name in &list.names {
                add(out, format!("list{k} names {}", ext(&decode_ansi(name))), 1);
            }
            for row in &list.rows {
                rows += 1;
                let Some(name) = list.names.get(row.index as usize) else {
                    add(out, format!("list{k} rows (no name)"), 1);
                    continue;
                };
                let name = decode_ansi(name);
                add(out, format!("list{k} rows {}", ext(&name)), 1);
                let folder = PLACEMENT_LISTS[k].folder;
                let model = format!("{folder}\\{name}").to_ascii_lowercase();
                here.insert(model.clone());
                named.models.entry(model).or_insert(
                    [
                        "list0", "list1", "list2", "list3", "list4", "list5", "list6",
                    ][k],
                );
            }
        }
        most(out, "most models in a map", here.len());
        most(out, "most rows in a map", rows);
    }
}

fn reader_name(r: Reader) -> &'static str {
    match r {
        Reader::Character => "3dc",
        Reader::Cloth => "cloth",
        Reader::Item => "3do",
        Reader::Static => "smod",
        Reader::Morph => "vani",
        Reader::Dungeon => "dg",
    }
}

/// `n` in a dungeon's layout words, "... textures, <n> lightmaps, ...".
fn lightmap_count(layout: &str) -> usize {
    let before = layout.split(" lightmaps").next().unwrap_or("");
    before
        .rsplit(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

fn models(
    c: &Client,
    named: &Named,
    out: &mut Counts,
    notes: &mut Vec<String>,
) -> BTreeSet<String> {
    let mut textures = BTreeSet::new();
    for (model, list) in &named.models {
        add(out, format!("models {list}"), 1);
        let file = model.rsplit('\\').next().unwrap_or(model);
        let path = if c.files.contains_key(model) {
            add(out, "models at the folder", 1);
            model.clone()
        } else if let Some(at) = c.by_file.get(file).and_then(|p| p.first()) {
            add(out, "models elsewhere", 1);
            notes.push(format!("{model} is at {at}"));
            at.clone()
        } else {
            add(out, "models absent", 1);
            notes.push(format!("{model} is absent"));
            continue;
        };
        let Some(reader) = reader_of(&path) else {
            add(out, format!("models no reader {}", ext(&path)), 1);
            continue;
        };
        let r = reader_name(reader);
        let bytes = c.bytes(&path).unwrap();
        let opened = match read(reader, &bytes, c.episode8, 0) {
            Ok(opened) => opened,
            Err(e) => {
                add(out, format!("{r} refused"), 1);
                notes.push(format!("{path}: {e}"));
                continue;
            }
        };
        let m = &opened.model;
        add(out, format!("{r} read"), 1);
        add(out, format!("{r} bytes"), bytes.len());
        add(
            out,
            format!("{r} skeletons"),
            usize::from(m.skeleton.is_some()),
        );
        if let Some(morph) = m.morph {
            add(out, format!("{r} with frames"), 1);
            most(out, &format!("{r} most frames"), morph.frame_count as usize);
        }
        for mesh in &m.meshes {
            let v = mesh.positions.len() / 3;
            add(out, format!("{r} meshes"), 1);
            add(out, format!("{r} vertices"), v);
            add(out, format!("{r} triangles"), mesh.indices.len() / 3);
            add(
                out,
                format!("{r} meshes no triangles"),
                usize::from(mesh.indices.is_empty()),
            );
            add(
                out,
                format!("{r} meshes with uvs"),
                usize::from(mesh.uvs.len() == v * 2),
            );
            add(
                out,
                format!("{r} meshes with normals"),
                usize::from(mesh.normals.len() == v * 3),
            );
            add(
                out,
                format!("{r} meshes with colours"),
                usize::from(mesh.colors.len() == v),
            );
            add(
                out,
                format!("{r} meshes with lightmap uvs"),
                usize::from(mesh.lightmap_uvs.len() == v * 2),
            );
            add(
                out,
                format!("{r} meshes with a texture"),
                usize::from(mesh.texture.is_some()),
            );
            add(
                out,
                format!("{r} meshes with a lightmap"),
                usize::from(mesh.lightmap.is_some()),
            );
            add(
                out,
                format!("{r} meshes skinned"),
                usize::from(mesh.skin.is_some()),
            );
            // A slot whose name is empty would reach the page's `miss` with an empty name.
            let empty = mesh
                .texture
                .and_then(|t| m.textures.get(t))
                .is_some_and(|t| t.path.is_none());
            add(
                out,
                format!("{r} meshes on an empty texture name"),
                usize::from(empty),
            );
        }
        for t in &m.textures {
            match (&t.problem, &t.path) {
                (Some(_), _) => add(out, "texture names refused", 1),
                (None, Some(p)) => {
                    textures.insert(p.to_ascii_lowercase());
                }
                (None, None) => add(out, "texture names empty", 1),
            }
        }
        if reader == Reader::Dungeon {
            let (dir, name) = path.rsplit_once('\\').unwrap_or(("", &path));
            let base = &name[..name.len().saturating_sub(3)];
            for n in 0..lightmap_count(&opened.layout) {
                let at = format!("{dir}\\{base}\\{base}_l{n}.dds");
                let found = c.files.contains_key(&at);
                add(
                    out,
                    if found {
                        "lightmaps found"
                    } else {
                        "lightmaps absent"
                    },
                    1,
                );
                if !found {
                    notes.push(format!("lightmap {at} is absent"));
                }
                if let Some(bytes) = c.bytes(&at) {
                    add(out, "lightmap bytes", bytes.len());
                }
            }
        }
    }
    textures
}

fn textures(c: &Client, wanted: &BTreeSet<String>, out: &mut Counts, notes: &mut Vec<String>) {
    for path in wanted {
        add(out, format!("textures named {}", ext(path)), 1);
        let Some(bytes) = c.bytes(path) else {
            add(out, "textures absent", 1);
            notes.push(format!("texture {path} is absent"));
            continue;
        };
        add(out, "texture bytes", bytes.len());
        let kind = Own::of(&bytes).map_or("unknown".to_owned(), |k| {
            format!("{k:?}").to_ascii_lowercase()
        });
        add(out, format!("textures by bytes {kind}"), 1);
        match read_image(&bytes, ext(path).trim_start_matches('.')) {
            Ok(image) => {
                add(out, "textures read", 1);
                // `texture_open` gives an old client's 32-bit BMP its alpha (`client_alpha`); `model_texture` does not.
                if let Stored::Rgba(levels) = &image.stored {
                    let mut level = levels[0].clone();
                    client_alpha(&bytes, &mut level);
                    if level != levels[0] {
                        add(out, "textures whose alpha model_texture loses", 1);
                    }
                }
            }
            Err(e) => {
                add(out, "textures refused", 1);
                notes.push(format!("texture {path}: {e}"));
            }
        }
    }
}

fn run(dir: &Path) -> (Counts, Vec<String>) {
    let c = Client::open(dir);
    let (mut out, mut notes, mut named) = (Counts::new(), Vec::new(), Named::default());
    // Shown when none: what the page finds today, and what is not where it is looked for.
    for key in [
        "models the page finds",
        "lightmaps the page finds",
        "models elsewhere",
        "models absent",
        "textures absent",
        "textures whose alpha model_texture loses",
        "wld refused",
    ] {
        add(&mut out, key, 0);
    }
    maps(&c, &mut out, &mut named);
    let wanted = models(&c, &named, &mut out, &mut notes);
    textures(&c, &wanted, &mut out, &mut notes);
    (out, notes)
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn what_the_map_page_needs_to_draw_an_old_clients_things_is_counted_on_the_four_clients() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let outcomes: Vec<(Counts, Vec<String>)> = std::thread::scope(|s| {
        let runs: Vec<_> = CLIENTS
            .map(|name| samples.join(name))
            .into_iter()
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (name, (counts, notes)) in CLIENTS.iter().zip(&outcomes) {
        println!("{name}: {counts:#?}");
        println!(
            "{name}: {} notes, the first 40: {:#?}",
            notes.len(),
            &notes[..notes.len().min(40)]
        );
    }
    let got: Vec<Vec<(&str, usize)>> = outcomes
        .iter()
        .map(|(c, _)| c.iter().map(|(k, n)| (k.as_str(), *n)).collect())
        .collect();
    assert_eq!(got, EXPECTED, "what the map page needs, per client");
    let named: Vec<&[String]> = outcomes.iter().map(|(_, n)| n.as_slice()).collect();
    assert_eq!(named, EXPECTED_NOTES, "what is absent, by name");
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}

/// The counts of the first run (2026-12-14), per client.
#[rustfmt::skip]
const EXPECTED: [&[(&str, usize)]; 4] = [
    &[
        ("dg bytes", 122862342), ("dg meshes", 19339), ("dg meshes no triangles", 0),
        ("dg meshes on an empty texture name", 0), ("dg meshes skinned", 0), ("dg meshes with a lightmap", 19339),
        ("dg meshes with a texture", 19328), ("dg meshes with colours", 19339),
        ("dg meshes with lightmap uvs", 19339), ("dg meshes with normals", 19339), ("dg meshes with uvs", 19339),
        ("dg read", 41), ("dg skeletons", 0), ("dg triangles", 1194741), ("dg vertices", 2547047), ("layout .dg", 51),
        ("lightmap bytes", 14352070), ("lightmaps absent", 4), ("lightmaps found", 310),
        ("lightmaps the page finds", 0), ("list0 names .smod", 843), ("list0 rows .smod", 7692),
        ("list1 names .smod", 1935), ("list1 rows .smod", 19015), ("list2 names .smod", 625),
        ("list2 rows .smod", 22717), ("list3 names .smod", 338), ("list3 rows .smod", 219841),
        ("list4 names .vani", 106), ("list4 rows .vani", 6698), ("list5 names .vani", 105),
        ("list5 rows .vani", 104025), ("list6 names .dg", 5), ("list6 rows .dg", 5), ("models absent", 0),
        ("models at the folder", 1367), ("models elsewhere", 0), ("models layout", 38), ("models list0", 322),
        ("models list1", 621), ("models list2", 207), ("models list3", 115), ("models list4", 36),
        ("models list5", 25), ("models list6", 3), ("models the page finds", 0), ("most models in a map", 295),
        ("most rows in a map", 65899), ("smod bytes", 81621619), ("smod meshes", 7917),
        ("smod meshes no triangles", 0), ("smod meshes on an empty texture name", 0), ("smod meshes skinned", 0),
        ("smod meshes with a lightmap", 0), ("smod meshes with a texture", 7880), ("smod meshes with colours", 7917),
        ("smod meshes with lightmap uvs", 0), ("smod meshes with normals", 7917), ("smod meshes with uvs", 7917),
        ("smod read", 1265), ("smod skeletons", 0), ("smod triangles", 1331125), ("smod vertices", 1964461),
        ("texture bytes", 163211512), ("texture names empty", 7), ("textures absent", 1),
        ("textures by bytes dds", 2852), ("textures named .dds", 2853), ("textures read", 2852),
        ("textures whose alpha model_texture loses", 0), ("vani bytes", 12777871), ("vani meshes", 106),
        ("vani meshes no triangles", 0), ("vani meshes on an empty texture name", 0), ("vani meshes skinned", 0),
        ("vani meshes with a lightmap", 0), ("vani meshes with a texture", 106), ("vani meshes with colours", 106),
        ("vani meshes with lightmap uvs", 0), ("vani meshes with normals", 106), ("vani meshes with uvs", 106),
        ("vani most frames", 91), ("vani read", 61), ("vani skeletons", 0), ("vani triangles", 15428),
        ("vani vertices", 15926), ("vani with frames", 61), ("wld dungeon", 51), ("wld field", 29),
        ("wld refused", 0),
    ],
    &[
        ("dg bytes", 147884086), ("dg meshes", 21412), ("dg meshes no triangles", 0),
        ("dg meshes on an empty texture name", 0), ("dg meshes skinned", 0), ("dg meshes with a lightmap", 21412),
        ("dg meshes with a texture", 21401), ("dg meshes with colours", 21412),
        ("dg meshes with lightmap uvs", 21412), ("dg meshes with normals", 21412), ("dg meshes with uvs", 21412),
        ("dg read", 48), ("dg skeletons", 0), ("dg triangles", 1398126), ("dg vertices", 3067300), ("layout .dg", 58),
        ("lightmap bytes", 19321150), ("lightmaps absent", 4), ("lightmaps found", 382),
        ("lightmaps the page finds", 0), ("list0 names .smod", 1042), ("list0 rows .smod", 10128),
        ("list1 names .smod", 2493), ("list1 rows .smod", 24577), ("list2 names .smod", 870),
        ("list2 rows .smod", 28782), ("list3 names .smod", 541), ("list3 rows .smod", 304452),
        ("list4 names .vani", 147), ("list4 rows .vani", 7028), ("list5 names .vani", 144),
        ("list5 rows .vani", 111741), ("list6 names .dg", 5), ("list6 rows .dg", 5), ("models absent", 0),
        ("models at the folder", 1792), ("models elsewhere", 0), ("models layout", 45), ("models list0", 393),
        ("models list1", 804), ("models list2", 261), ("models list3", 182), ("models list4", 61),
        ("models list5", 43), ("models list6", 3), ("models the page finds", 0), ("most models in a map", 336),
        ("most rows in a map", 65899), ("smod bytes", 95921928), ("smod meshes", 8873),
        ("smod meshes no triangles", 0), ("smod meshes on an empty texture name", 0), ("smod meshes skinned", 0),
        ("smod meshes with a lightmap", 0), ("smod meshes with a texture", 8835), ("smod meshes with colours", 8873),
        ("smod meshes with lightmap uvs", 0), ("smod meshes with normals", 8873), ("smod meshes with uvs", 8873),
        ("smod read", 1640), ("smod skeletons", 0), ("smod triangles", 1659615), ("smod vertices", 2289600),
        ("texture bytes", 238911603), ("texture names empty", 7), ("textures absent", 2),
        ("textures by bytes dds", 3266), ("textures named .dds", 3268), ("textures read", 3266),
        ("textures whose alpha model_texture loses", 0), ("vani bytes", 47934386), ("vani meshes", 199),
        ("vani meshes no triangles", 0), ("vani meshes on an empty texture name", 0), ("vani meshes skinned", 0),
        ("vani meshes with a lightmap", 0), ("vani meshes with a texture", 199), ("vani meshes with colours", 199),
        ("vani meshes with lightmap uvs", 0), ("vani meshes with normals", 199), ("vani meshes with uvs", 199),
        ("vani most frames", 121), ("vani read", 104), ("vani skeletons", 0), ("vani triangles", 30957),
        ("vani vertices", 29989), ("vani with frames", 104), ("wld dungeon", 58), ("wld field", 33),
        ("wld refused", 0),
    ],
    &[
        ("dg bytes", 196798756), ("dg meshes", 24423), ("dg meshes no triangles", 0),
        ("dg meshes on an empty texture name", 0), ("dg meshes skinned", 0), ("dg meshes with a lightmap", 24423),
        ("dg meshes with a texture", 24406), ("dg meshes with colours", 24423),
        ("dg meshes with lightmap uvs", 24423), ("dg meshes with normals", 24423), ("dg meshes with uvs", 24423),
        ("dg read", 55), ("dg skeletons", 0), ("dg triangles", 1827064), ("dg vertices", 4104900), ("layout .dg", 69),
        ("lightmap bytes", 25188422), ("lightmaps absent", 4), ("lightmaps found", 479),
        ("lightmaps the page finds", 0), ("list0 names .smod", 1163), ("list0 rows .smod", 10372),
        ("list1 names .smod", 3043), ("list1 rows .smod", 31540), ("list2 names .smod", 978),
        ("list2 rows .smod", 31228), ("list3 names .smod", 658), ("list3 rows .smod", 357645),
        ("list4 names .vani", 180), ("list4 rows .vani", 7032), ("list5 names .vani", 162),
        ("list5 rows .vani", 121060), ("list6 names .dg", 5), ("list6 rows .dg", 5), ("models absent", 0),
        ("models at the folder", 2043), ("models elsewhere", 0), ("models layout", 52), ("models list0", 427),
        ("models list1", 956), ("models list2", 283), ("models list3", 210), ("models list4", 63),
        ("models list5", 49), ("models list6", 3), ("models the page finds", 0), ("most models in a map", 409),
        ("most rows in a map", 65899), ("smod bytes", 116399368), ("smod meshes", 9751),
        ("smod meshes no triangles", 0), ("smod meshes on an empty texture name", 0), ("smod meshes skinned", 0),
        ("smod meshes with a lightmap", 0), ("smod meshes with a texture", 9710), ("smod meshes with colours", 9751),
        ("smod meshes with lightmap uvs", 0), ("smod meshes with normals", 9751), ("smod meshes with uvs", 9751),
        ("smod read", 1876), ("smod skeletons", 0), ("smod triangles", 2086745), ("smod vertices", 2754739),
        ("texture bytes", 293576720), ("texture names empty", 8), ("textures absent", 0),
        ("textures by bytes dds", 3492), ("textures named .dds", 3492), ("textures read", 3492),
        ("textures whose alpha model_texture loses", 0), ("vani bytes", 51908984), ("vani meshes", 215),
        ("vani meshes no triangles", 0), ("vani meshes on an empty texture name", 0), ("vani meshes skinned", 0),
        ("vani meshes with a lightmap", 0), ("vani meshes with a texture", 215), ("vani meshes with colours", 215),
        ("vani meshes with lightmap uvs", 0), ("vani meshes with normals", 215), ("vani meshes with uvs", 215),
        ("vani most frames", 121), ("vani read", 112), ("vani skeletons", 0), ("vani triangles", 33069),
        ("vani vertices", 33015), ("vani with frames", 112), ("wld dungeon", 69), ("wld field", 34),
        ("wld refused", 0),
    ],
    &[
        ("dg bytes", 213262974), ("dg meshes", 26136), ("dg meshes no triangles", 0),
        ("dg meshes on an empty texture name", 0), ("dg meshes skinned", 0), ("dg meshes with a lightmap", 26136),
        ("dg meshes with a texture", 26119), ("dg meshes with colours", 26136),
        ("dg meshes with lightmap uvs", 26136), ("dg meshes with normals", 26136), ("dg meshes with uvs", 26136),
        ("dg read", 64), ("dg skeletons", 0), ("dg triangles", 1961449), ("dg vertices", 4450035), ("layout .dg", 97),
        ("lightmap bytes", 26309974), ("lightmaps absent", 4), ("lightmaps found", 534),
        ("lightmaps the page finds", 0), ("list0 names .smod", 1586), ("list0 rows .smod", 11638),
        ("list1 names .smod", 4805), ("list1 rows .smod", 48864), ("list2 names .smod", 1645),
        ("list2 rows .smod", 42301), ("list3 names .smod", 1201), ("list3 rows .smod", 511754),
        ("list4 names .vani", 263), ("list4 rows .vani", 7460), ("list5 names .vani", 248),
        ("list5 rows .vani", 118800), ("list6 names .dg", 6), ("list6 rows .dg", 6), ("models absent", 1),
        ("models at the folder", 2349), ("models elsewhere", 0), ("models layout", 62), ("models list0", 461),
        ("models list1", 1096), ("models list2", 353), ("models list3", 260), ("models list4", 61),
        ("models list5", 54), ("models list6", 3), ("models the page finds", 0), ("most models in a map", 447),
        ("most rows in a map", 66201), ("smod bytes", 132518949), ("smod meshes", 10650),
        ("smod meshes no triangles", 0), ("smod meshes on an empty texture name", 0), ("smod meshes skinned", 0),
        ("smod meshes with a lightmap", 0), ("smod meshes with a texture", 10608),
        ("smod meshes with colours", 10650), ("smod meshes with lightmap uvs", 0),
        ("smod meshes with normals", 10650), ("smod meshes with uvs", 10650), ("smod read", 2170),
        ("smod skeletons", 0), ("smod triangles", 2420725), ("smod vertices", 3131443), ("texture bytes", 342982603),
        ("texture names empty", 8), ("textures absent", 0), ("textures by bytes dds", 3817),
        ("textures named .dds", 3817), ("textures read", 3817), ("textures whose alpha model_texture loses", 0),
        ("vani bytes", 55571695), ("vani meshes", 219), ("vani meshes no triangles", 0),
        ("vani meshes on an empty texture name", 0), ("vani meshes skinned", 0), ("vani meshes with a lightmap", 0),
        ("vani meshes with a texture", 219), ("vani meshes with colours", 219), ("vani meshes with lightmap uvs", 0),
        ("vani meshes with normals", 219), ("vani meshes with uvs", 219), ("vani most frames", 121),
        ("vani read", 115), ("vani skeletons", 0), ("vani triangles", 33762), ("vani vertices", 34031),
        ("vani with frames", 115), ("wld dungeon", 97), ("wld field", 48), ("wld refused", 2),
    ],
];

/// Every model, texture and lightmap not where it is looked for, per client, by name.
const EXPECTED_NOTES: [&[&str]; 4] = [
    &[
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l0.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l1.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l2.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l3.dds is absent",
        r"texture entity\texture\d_weapon.dds is absent",
    ],
    &[
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l0.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l1.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l2.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l3.dds is absent",
        r"texture entity\texture\d_weapon.dds is absent",
        r"texture entity\texture\r2_dun1_vinemonster00.dds is absent",
    ],
    &[
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l0.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l1.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l2.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l3.dds is absent",
    ],
    &[
        r"world\dungeon\item_dun1.dg is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l0.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l1.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l2.dds is absent",
        r"lightmap world\dungeon\login_eternity_territory_01\login_eternity_territory_01_l3.dds is absent",
    ],
];
