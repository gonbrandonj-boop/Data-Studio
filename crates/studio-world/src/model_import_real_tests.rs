//! Real: models of the test clients (a folder client, `STUDIO_FOLDER_CLIENT`; packed ones, `STUDIO_EP6_DATA` and
//! `STUDIO_NOTORIOUS_DATA`) of three kinds (static models, items and character meshes), exported with their real
//! pictures as a `.glb` (the studio's own exporter) and as an `.obj` with its `.mtl` and pictures (the small writer
//! below), then imported again: as a static model, and an item's `.glb` as a `.3DO`. Their vertices, triangles,
//! shape and picture must come back. Nothing is written to disk. A client that is not on this machine is skipped.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use super::*;
use studio_formats::file_name::decode_ansi;
use studio_formats::model::PreviewModel;
use studio_formats::model::glb::{to_original, write};
use studio_formats::sah::{Saf, Sah};
use studio_formats::texture::codec::encode_png;
use studio_formats::texture::import::read_image;
use studio_formats::texture::legacy_write::level0;

/// Models of each kind taken from each client.
const EACH: usize = 4;

/// A client's files: by lower-case path, where to read each.
enum Files {
    Folder(BTreeMap<String, PathBuf>),
    Packed(BTreeMap<String, (u64, u32)>, Saf),
}

impl Files {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        match self {
            Files::Folder(files) => std::fs::read(files.get(path)?).ok(),
            Files::Packed(files, saf) => {
                let &(offset, size) = files.get(path)?;
                saf.read(offset, size).ok()
            }
        }
    }

    fn paths(&self) -> Vec<&String> {
        match self {
            Files::Folder(files) => files.keys().collect(),
            Files::Packed(files, _) => files.keys().collect(),
        }
    }
}

fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<String, PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, root, out);
        } else if let Ok(inside) = path.strip_prefix(root) {
            let name = inside.to_string_lossy().replace('/', "\\");
            out.insert(name.to_ascii_lowercase(), path);
        }
    }
}

/// The clients on this machine, by name.
fn clients() -> Vec<(String, Files)> {
    let mut out = Vec::new();
    if let Some(dir) = std::env::var_os("STUDIO_FOLDER_CLIENT") {
        let data = Path::new(&dir).join("data");
        let mut files = BTreeMap::new();
        walk(&data, &data, &mut files);
        if !files.is_empty() {
            out.push((data.display().to_string(), Files::Folder(files)));
        }
    }
    let packed = [
        std::env::var_os("STUDIO_EP6_DATA").map(PathBuf::from),
        Some(
            std::env::var_os("STUDIO_NOTORIOUS_DATA")
                .map_or_else(|| PathBuf::from(r"D:\NotoriousCaptureData"), PathBuf::from),
        ),
    ];
    for dir in packed.into_iter().flatten() {
        let (Ok(index), Ok(saf)) = (
            Sah::read(&dir.join("data.sah")),
            Saf::open(&dir.join("data.saf")),
        ) else {
            eprintln!("{} skipped: no readable data.sah", dir.display());
            continue;
        };
        let files = (index.files().into_iter())
            .map(|(path, f)| {
                let path = decode_ansi(&path).replace('/', "\\");
                (path.to_ascii_lowercase(), (f.offset, f.size))
            })
            .collect();
        out.push((dir.display().to_string(), Files::Packed(files, saf)));
    }
    out
}

/// A picture of the client as level 0, when it reads and fits the importer.
fn picture(files: &Files, path: &str) -> Option<EmbeddedImage> {
    let image = read_image(&files.read(path)?, "dds").ok()?;
    let rgba = level0(&image).ok()?;
    let fits = image.width.max(image.height) <= atlas::LARGEST_SIDE;
    fits.then_some(EmbeddedImage {
        width: image.width,
        height: image.height,
        rgba,
    })
}

/// One model taken from a client: its meshes and each one's picture.
struct Taken {
    what: String,
    reader: Reader,
    meshes: Vec<(PreviewMesh, EmbeddedImage)>,
}

/// `path` read as `reader`, by either rule of collision.
fn opened(reader: Reader, bytes: &[u8]) -> Option<PreviewModel> {
    [false, true]
        .into_iter()
        .find_map(|episode8| read(reader, bytes, episode8, 0).ok())
        .map(|o| o.model)
}

/// Up to [`EACH`] static models, items and character meshes of a client, with their pictures.
fn taken(name: &str, files: &Files) -> Vec<Taken> {
    let paths: Vec<String> = files.paths().into_iter().cloned().collect();
    let dds: Vec<&String> = paths.iter().filter(|p| p.ends_with(".dds")).collect();
    let mut out = Vec::new();
    let kinds: [(&str, &str, Reader); 3] = [
        ("entity\\", ".smod", Reader::Static),
        ("item\\3do\\", ".3do", Reader::Item),
        ("character\\", ".3dc", Reader::Character),
    ];
    for (folder, extension, reader) in kinds {
        let mut found = 0;
        for path in paths
            .iter()
            .filter(|p| p.starts_with(folder) && p.ends_with(extension))
        {
            if found == EACH {
                break;
            }
            if reader == Reader::Character && path.contains("cloak") {
                continue;
            }
            let Some(model) = files.read(path).and_then(|b| opened(reader, &b)) else {
                continue;
            };
            // A static model names its pictures; an item's or a character's is the one of its name, else its folder's.
            let own = |mesh: &PreviewMesh| -> Option<EmbeddedImage> {
                match reader {
                    Reader::Static => {
                        let t = model.textures.get(mesh.texture?)?;
                        picture(files, &t.path.as_ref()?.to_ascii_lowercase())
                    }
                    _ => {
                        let stem = path.rsplit_once('.')?.0.rsplit_once('\\')?.1;
                        let folder = path.rsplit_once('\\')?.0.rsplit_once('\\')?.0;
                        let named = format!("{folder}\\dds\\{stem}.dds");
                        let first = dds
                            .iter()
                            .find(|d| d.starts_with(&format!("{folder}\\dds\\")));
                        picture(files, &named).or_else(|| picture(files, first?))
                    }
                }
            };
            let meshes: Option<Vec<_>> = model
                .meshes
                .iter()
                .filter(|m| !m.indices.is_empty())
                .map(|m| {
                    let mut mesh = m.clone();
                    // Drawn as stored: the importer makes static models.
                    mesh.skin = None;
                    Some((mesh, own(m)?))
                })
                .collect();
            let Some(meshes) = meshes.filter(|m| !m.is_empty()) else {
                continue;
            };
            out.push(Taken {
                what: format!("{name}:{path}"),
                reader,
                meshes,
            });
            found += 1;
        }
    }
    out
}

/// `meshes` as an `.obj` (right-handed: Z turned over, triangles turned back, `vt`'s bottom row first), its `.mtl` and
/// a PNG per mesh, by their names beside it.
fn obj_files(meshes: &[(PreviewMesh, EmbeddedImage)]) -> (Vec<u8>, HashMap<String, Vec<u8>>) {
    use std::fmt::Write;
    let (mut obj, mut mtl) = (String::from("mtllib model.mtl\n"), String::new());
    let mut side = HashMap::new();
    let mut base = 1;
    for (k, (mesh, image)) in meshes.iter().enumerate() {
        let png = format!("picture{k}.png");
        side.insert(
            png.clone(),
            encode_png(image.width, image.height, &image.rgba).unwrap(),
        );
        writeln!(mtl, "newmtl m{k}\nKd 1 1 1\nmap_Kd {png}").unwrap();
        writeln!(obj, "o part{k}\nusemtl m{k}").unwrap();
        let n = mesh.positions.len() / 3;
        for p in mesh.positions.as_chunks::<3>().0 {
            writeln!(obj, "v {} {} {}", p[0], p[1], -p[2]).unwrap();
        }
        for t in mesh.uvs.as_chunks::<2>().0 {
            writeln!(obj, "vt {} {}", t[0], 1.0 - t[1]).unwrap();
        }
        for v in mesh.normals.as_chunks::<3>().0 {
            writeln!(obj, "vn {} {} {}", v[0], v[1], -v[2]).unwrap();
        }
        for t in mesh.indices.as_chunks::<3>().0 {
            let c = |i: u32| {
                let i = i as usize + base;
                format!("{i}/{i}/{i}")
            };
            writeln!(obj, "f {} {} {}", c(t[0]), c(t[2]), c(t[1])).unwrap();
        }
        base += n;
    }
    side.insert("model.mtl".to_owned(), mtl.into_bytes());
    (obj.into_bytes(), side)
}

/// The peak signal to noise of `b` against `a`, in dB.
fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let error = a
        .iter()
        .zip(b)
        .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
        .sum::<f64>();
    match error / a.len() as f64 {
        0.0 => f64::INFINITY,
        mean => 10.0 * (255.0 * 255.0 / mean).log10(),
    }
}

/// The vertices a mesh's triangles use, its triangles, its box and the summed area of its triangles.
fn shape(meshes: &[&PreviewMesh]) -> (usize, usize, [f32; 6], f64) {
    let (mut used, mut triangles, mut area) = (0, 0, 0.0);
    let mut bounds = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
    for mesh in meshes {
        let mut seen = std::collections::HashSet::<u32>::new();
        let point = |i: u32| {
            let p = &mesh.positions[i as usize * 3..][..3];
            [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]
        };
        for t in mesh.indices.as_chunks::<3>().0 {
            seen.extend(t);
            let [a, b, c] = t.map(point);
            let (u, w) = (
                [0, 1, 2].map(|k| b[k] - a[k]),
                [0, 1, 2].map(|k| c[k] - a[k]),
            );
            let n = [
                u[1] * w[2] - u[2] * w[1],
                u[2] * w[0] - u[0] * w[2],
                u[0] * w[1] - u[1] * w[0],
            ];
            area += n.iter().map(|x| x * x).sum::<f64>().sqrt() / 2.0;
            for p in [a, b, c] {
                for k in 0..3 {
                    bounds[k] = bounds[k].min(p[k] as f32);
                    bounds[k + 3] = bounds[k + 3].max(p[k] as f32);
                }
            }
        }
        used += seen.len();
        triangles += mesh.indices.len() / 3;
    }
    (used, triangles, bounds, area)
}

/// The mean colour of `image` at the middles of `mesh`'s triangles, the picture repeated.
fn colour_sum(mesh: &PreviewMesh, image: &EmbeddedImage, sum: &mut [f64; 4]) {
    for t in mesh.indices.as_chunks::<3>().0 {
        let uv = |k: usize| {
            t.iter()
                .map(|&i| f64::from(mesh.uvs[i as usize * 2 + k]))
                .sum::<f64>()
                / 3.0
        };
        let at = |v: f64, side: u32| {
            ((v * f64::from(side)).floor() as i64).rem_euclid(i64::from(side)) as usize
        };
        let (x, y) = (at(uv(0), image.width), at(uv(1), image.height));
        let p = &image.rgba[(y * image.width as usize + x) * 4..][..4];
        (0..4).for_each(|c| sum[c] += f64::from(p[c]));
    }
}

/// The static model `made` read as the game reads it, and its picture.
fn reopened(made: &StaticModel) -> (PreviewModel, EmbeddedImage) {
    let model = read(Reader::Static, &made.smod, false, 0).unwrap().model;
    let image = read_image(&made.texture, "dds").unwrap();
    let rgba = level0(&image).unwrap();
    (
        model,
        EmbeddedImage {
            width: image.width,
            height: image.height,
            rgba,
        },
    )
}

/// What `made` holds against `was`: same vertices and triangles, the same box and area, and the colours its triangles
/// draw: the worst mean difference of a channel from the originals', of 255.
fn check(what: &str, was: &[(PreviewMesh, EmbeddedImage)], made: &StaticModel) -> f64 {
    let (model, image) = reopened(made);
    let before: Vec<&PreviewMesh> = was.iter().map(|(m, _)| m).collect();
    let (v0, t0, b0, a0) = shape(&before);
    let (v1, t1, b1, a1) = shape(&[&model.meshes[0]]);
    assert_eq!((made.vertices, made.triangles), (v0, t0), "{what}");
    assert_eq!((v1, t1), (v0, t0), "{what}");
    let size = (0..3).map(|k| b0[k + 3] - b0[k]).fold(1.0, f32::max);
    assert!(
        b0.iter()
            .zip(&b1)
            .all(|(a, b)| (a - b).abs() <= size * 1e-5),
        "{what}: box {b0:?} became {b1:?}"
    );
    assert!(
        (a0 - a1).abs() <= a0 * 1e-4 + 1e-9,
        "{what}: area {a0} became {a1}"
    );
    let (mut sum0, mut sum1) = ([0.0; 4], [0.0; 4]);
    for (mesh, picture) in was {
        colour_sum(mesh, picture, &mut sum0);
    }
    colour_sum(&model.meshes[0], &image, &mut sum1);
    (0..4)
        .map(|c| (sum0[c] - sum1[c]).abs() / t0 as f64)
        .fold(0.0, f64::max)
}

#[test]
fn real_models_exported_as_glb_and_obj_come_back_through_the_importer() {
    let clients = clients();
    let mut done: BTreeMap<&str, usize> = BTreeMap::new();
    let mut worst: f64 = 0.0;
    let mut packed = 0;
    for (name, files) in &clients {
        let models = taken(name, files);
        eprintln!("{name}: {} models", models.len());
        for (n, taken) in models.iter().enumerate() {
            let what = &taken.what;
            let file = format!("real{n}");
            // The .obj, every mesh with its own picture: several pictures are packed into one.
            let (obj, side) = obj_files(&taken.meshes);
            let mut open = |path: &str| {
                side.get(path)
                    .cloned()
                    .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
            };
            let made = static_model_obj(&obj, &file, &mut open)
                .unwrap_or_else(|e| panic!("{what} as .obj: {e:?}"));
            let distinct = taken
                .meshes
                .iter()
                .enumerate()
                .filter(|(i, (_, p))| !taken.meshes[..*i].iter().any(|(_, q)| q == p));
            if distinct.count() > 1 {
                packed += 1;
            }
            let off = check(&format!("{what} as .obj"), &taken.meshes, &made);
            worst = worst.max(off);
            assert!(off <= 24.0, "{what} as .obj: colours off by {off}");

            // The .glb of its first mesh: as a static model, and an item's as a .3DO again.
            let (mesh, image) = &taken.meshes[0];
            let drawn = write::Drawn {
                mesh,
                image,
                alpha: 1,
            };
            let glb = write::item(&file, &drawn).unwrap_or_else(|e| panic!("{what} as .glb: {e}"));
            let made =
                static_model(&glb, &file).unwrap_or_else(|e| panic!("{what} from .glb: {e:?}"));
            let one = [(
                mesh.clone(),
                EmbeddedImage {
                    width: image.width,
                    height: image.height,
                    rgba: image.rgba.clone(),
                },
            )];
            let off = check(&format!("{what} as .glb"), &one, &made);
            worst = worst.max(off);
            assert!(off <= 24.0, "{what} as .glb: colours off by {off}");
            // One picture is kept as it is, then stored as the game's DDS: near the original.
            let (_, stored) = reopened(&made);
            assert_eq!(
                (stored.width, stored.height),
                (image.width, image.height),
                "{what}"
            );
            let quality = psnr(&stored.rgba, &image.rgba);
            assert!(
                quality >= 25.0,
                "{what}: the picture came back at {quality} dB"
            );
            if taken.reader == Reader::Item {
                let back = to_original::read(&glb, GlbKind::Item, Some(1), None).unwrap();
                let item = read(Reader::Item, &back.parts[0].mesh, false, 0)
                    .unwrap()
                    .model;
                let (v, t, ..) = shape(&[&item.meshes[0]]);
                assert_eq!(
                    (v, t),
                    (shape(&[mesh]).0, mesh.indices.len() / 3),
                    "{what} as .3DO"
                );
                let white = image.rgba.iter().all(|v| *v == 255);
                assert_eq!(back.parts[0].is_white(), white, "{what} as .3DO");
            }
            *done
                .entry(match taken.reader {
                    Reader::Static => "static models",
                    Reader::Item => "items",
                    _ => "character meshes",
                })
                .or_default() += 1;
        }
    }
    eprintln!(
        "{} clients: {done:?} came back as .obj and .glb ({packed} with several pictures packed); worst mean colour \
         difference {worst:.2} of 255",
        clients.len()
    );
    if !clients.is_empty() {
        assert!(
            done.values().sum::<usize>() >= 20 || clients.len() < 2,
            "{done:?}"
        );
        assert!(done.len() == 3, "{done:?}");
    }
}
