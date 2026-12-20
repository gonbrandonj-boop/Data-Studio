//! Real (`STUDIO_LEGACY_SAMPLES`): every `.MLX` of four real clients (Episodes 4, 5, 6 and 8), read from its client's `data.saf` into
//! memory, reads and writes again byte for byte, and every set of it is drawn on each body of its profile: each part
//! the client holds is read by the client's reader. Nothing is written. Ignored unless asked for
//! (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::Arc;

use super::super::read;
use super::super::real_tests::{CLIENTS, listing, samples};
use super::{SetList, bodies_of, on_body};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::{TableDocument, raw_file};

/// Per client: files, empty files, MLX2 files, sets, sets drawn (a set on each body), parts drawn, parts the client
/// does not hold.
type Counts = (usize, usize, usize, usize, usize, usize, usize);

/// The counts of the first run (2026-12-12), per client.
const EXPECTED: [Counts; 4] = [
    (0, 0, 0, 0, 0, 0, 0),
    (0, 0, 0, 0, 0, 0, 0),
    (16, 0, 16, 3936, 5904, 22043, 13381),
    (16, 10, 4, 615, 924, 5482, 62),
];

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_mlx_reads_and_writes_byte_for_byte_and_each_set_is_drawn_on_its_bodies() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let store = legacy_layout::store().unwrap();
    let mut all = Vec::new();
    for client in CLIENTS {
        let dir = samples.join(client);
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        let files: HashMap<String, (u64, u32)> = (index.files().into_iter())
            .map(|(p, e)| {
                (
                    super::super::looks::in_client(&decode_ansi(&p)).to_ascii_lowercase(),
                    (e.offset, e.size),
                )
            })
            .collect();
        let bytes_of = |path: &str| {
            files
                .get(&path.to_ascii_lowercase())
                .map(|&(o, s)| saf.read(o, s).unwrap())
        };
        // Each table and mesh is read once.
        let mut read_tables: HashMap<String, Option<Arc<TableDocument>>> = HashMap::new();
        let mut tables = |path: &str| -> Result<Option<Arc<TableDocument>>, String> {
            if let Some(doc) = read_tables.get(path) {
                return Ok(doc.clone());
            }
            let doc = match bytes_of(path) {
                None => None,
                Some(bytes) => {
                    let schema = raw_file::schema_of_path(path).ok_or("no table")?;
                    let opened = raw_file::open(schema, &bytes, LAYOUT, &store)
                        .map_err(|e| e.to_string())?;
                    Some(Arc::new(
                        TableDocument::decode(&opened, &store).map_err(|e| e.to_string())?,
                    ))
                }
            };
            read_tables.insert(path.to_owned(), doc.clone());
            Ok(doc)
        };
        let mut meshes: HashMap<String, bool> = HashMap::new();
        let mut counts: Counts = (0, 0, 0, 0, 0, 0, 0);
        let mut names: Vec<&String> = files.keys().filter(|p| p.ends_with(".mlx")).collect();
        names.sort();
        for path in names {
            counts.0 += 1;
            let bytes = bytes_of(path).unwrap();
            let Some(list) = SetList::read(&bytes).unwrap_or_else(|e| panic!("{path}: {e}")) else {
                counts.1 += 1;
                continue;
            };
            assert_eq!(list.write(), bytes, "{path}");
            assert_eq!(list.with(&list.sets()).unwrap().write(), bytes, "{path}");
            counts.2 += usize::from(list.second);
            let sets = list.sets().len();
            counts.3 += sets;
            let bodies = bodies_of(path);
            assert!(!bodies.is_empty(), "{path}");
            for body in bodies {
                for set in 0..sets {
                    let drawn = on_body(&list, set, &body, &mut tables)
                        .unwrap_or_else(|e| panic!("{path} {set}: {e}"));
                    counts.4 += 1;
                    for part in &drawn.parts {
                        let held = *meshes.entry(part.mesh.clone()).or_insert_with(|| {
                            bytes_of(&part.mesh).is_some_and(|mesh| {
                                read(part.reader, &mesh, false, 0)
                                    .unwrap_or_else(|e| panic!("{}: {e}", part.mesh));
                                true
                            })
                        });
                        if held {
                            counts.5 += 1;
                        } else {
                            counts.6 += 1;
                        }
                    }
                }
            }
        }
        println!("{client}: {counts:?}");
        all.push(counts);
    }
    assert_eq!(listing(&samples), before, "the samples were written");
    assert_eq!(all, EXPECTED);
}
