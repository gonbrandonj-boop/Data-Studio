//! Real: every `.DG` of the test clients (a folder client, and the `data.sah` of two others) read and written again,
//! byte for byte; then each builder edit made on one and read again by the client's reader. Nothing is written to disk.
//! A client that is not on this machine is skipped.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::Path;

use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// A folder client (`STUDIO_FOLDER_CLIENT`, the folder holding `data\`) and two packed ones (`STUDIO_EP6_DATA` and
/// `SHAIYA_CORPUS_DIR`, each holding `data.sah`; a variable not set is passed over).
fn folder() -> Option<std::path::PathBuf> {
    std::env::var_os("STUDIO_FOLDER_CLIENT")
        .map(|d| Path::new(&d).join("data").join("world").join("dungeon"))
}
fn packed() -> Vec<std::path::PathBuf> {
    let mut out: Vec<_> = std::env::var_os("STUDIO_EP6_DATA")
        .map(Into::into)
        .into_iter()
        .collect();
    out.extend(std::env::var_os("SHAIYA_CORPUS_DIR").map(Into::into));
    out
}

/// Every `.DG` found, by its path.
fn dg_files() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for e in folder()
        .and_then(|f| std::fs::read_dir(f).ok())
        .into_iter()
        .flatten()
        .flatten()
    {
        let p = e.path();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dg")) {
            out.push((p.display().to_string(), std::fs::read(&p).unwrap()));
        }
    }
    for dir in packed() {
        let dir = dir.as_path();
        let Ok(index) = Sah::read(&dir.join("data.sah")) else {
            eprintln!("{} skipped: no readable data.sah", dir.display());
            continue;
        };
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            let path = decode_ansi(&path);
            if path.to_ascii_lowercase().ends_with(".dg") {
                let bytes = saf.read(entry.offset, entry.size).unwrap();
                out.push((format!("{}:{path}", dir.display()), bytes));
            }
        }
    }
    out
}

#[test]
fn every_real_dungeon_is_written_back_byte_for_byte() {
    let files = dg_files();
    let (mut same, mut refused) = (0, Vec::new());
    for (name, bytes) in &files {
        match Doc::parse(bytes) {
            Ok(doc) => {
                assert_eq!(&doc.write().unwrap(), bytes, "{name}");
                same += 1;
            }
            // The client's reader refuses it too: nothing to write.
            Err(e) => refused.push(format!("{name}: {e}")),
        }
    }
    eprintln!(
        "{} .DG files: {same} written back byte for byte; refused by the client's reader: {refused:?}",
        files.len()
    );
    assert!(files.is_empty() || same > 0);
}

#[test]
fn each_edit_on_a_real_dungeon_reads_again() {
    let files = dg_files();
    let mut docs = files.iter().filter_map(|(_, b)| Doc::parse(b).ok());
    let (Some(mut doc), Some(other)) = (docs.next(), docs.next()) else {
        return;
    };
    let pieces = doc.pieces();
    let (first, last) = (&pieces[0], &pieces[pieces.len() - 1]);
    let names = doc.names.len();
    doc.move_piece(first.node, first.object, [4.0, 0.0, -4.0])
        .unwrap();
    doc.turn_piece(first.node, first.object, 1).unwrap();
    doc.delete_piece(last.node, last.object).unwrap();
    let theirs = &other.pieces()[0];
    let from = Source {
        node: theirs.node,
        object: theirs.object,
        mesh: None,
    };
    let lit: HashMap<i32, i32> = (other.piece_lightmaps(from).unwrap().into_iter())
        .map(|k| (k, doc.add_lightmap().unwrap()))
        .collect();
    let root_before = collision_of(doc.root.1.as_ref().unwrap()).len();
    doc.place_piece(Some(&other), from, [8.0, 0.0, 8.0], (2, true), &lit)
        .unwrap();
    // A solid piece's triangles join the dungeon's collision (the root's, or another node's when it is full).
    let placed = doc.root.1.as_ref().unwrap().objects.last().unwrap();
    let all: usize = nodes(&doc).iter().map(|n| collision_of(n).len()).sum();
    assert!(all >= root_before + drawn(placed).len());
    let own = Source {
        node: first.node,
        object: first.object,
        mesh: Some(0),
    };
    doc.place_piece(None, own, [16.0, 0.0, 16.0], (0, false), &HashMap::new())
        .unwrap();
    let bytes = doc.write().unwrap();
    let again = Doc::parse(&bytes).unwrap();
    assert_eq!(again.pieces().len(), pieces.len() + 1);
    assert!(again.names.len() >= names);
    assert_eq!(again.lightmap_count(), doc.lightmap_count());
    assert_eq!(again.write().unwrap(), bytes);
}

/// Every node, depth first, as the reader numbers them.
fn nodes(doc: &Doc) -> Vec<&Node> {
    fn walk<'a>(n: &'a Node, out: &mut Vec<&'a Node>) {
        out.push(n);
        n.children
            .iter()
            .filter_map(|(_, c)| c.as_ref())
            .for_each(|c| walk(c, out));
    }
    let mut out = Vec::new();
    doc.root.1.iter().for_each(|r| walk(r, &mut out));
    out
}

type Tri = [[u32; 3]; 3];

/// The collision's triangles, each corner's bits, sorted.
fn collision_of(n: &Node) -> Vec<Tri> {
    let mut out: Vec<Tri> = n.collision.as_ref().map_or_else(Vec::new, |c| {
        (c.indices.chunks(3))
            .map(|t| [0, 1, 2].map(|k| c.positions[usize::from(t[k])].map(f32::to_bits)))
            .collect()
    });
    out.sort_unstable();
    out
}

/// The render triangles of `o`.
fn drawn(o: &Object) -> Vec<Tri> {
    (o.meshes.iter())
        .flat_map(|m| {
            m.indices
                .chunks(3)
                .map(|t| [0, 1, 2].map(|k| [0, 1, 2].map(|w| m.vertices[usize::from(t[k])][w])))
        })
        .collect()
}

/// The collision triangles of `n` that are not the share of object `object`: those lying whole in its box and in no
/// other object's box.
fn not_its_share(n: &Node, object: usize) -> Vec<Tri> {
    let whole = |t: &Tri, b: &([f32; 3], [f32; 3])| {
        t.iter()
            .all(|p| collision::inside(p.map(f32::from_bits), b))
    };
    let mine = collision::bounds(&n.objects[object]);
    let others: Vec<_> = (n.objects.iter().enumerate())
        .filter(|&(k, _)| k != object)
        .filter_map(|(_, o)| collision::bounds(o))
        .collect();
    (collision_of(n).into_iter())
        .filter(|t| {
            !(mine.as_ref().is_some_and(|b| whole(t, b)) && !others.iter().any(|b| whole(t, b)))
        })
        .collect()
}

/// `t` moved by `by`, its corners' bits.
fn moved(t: &Tri, by: [f32; 3]) -> Tri {
    t.map(|p| [0, 1, 2].map(|k| (f32::from_bits(p[k]) + by[k]).to_bits()))
}

/// On every real dungeon, the first piece whose collision is its own and the first whose collision is not are moved:
/// the first takes exactly its triangles along (the rest stay), the second's share gives way to its triangles as drawn
/// now and every other collision triangle of its node (those of no piece included) stays byte for byte. The second is
/// also taken out: then only its share goes. Each result is read again by the client's reader.
#[test]
fn collision_follows_a_moved_piece_on_every_real_dungeon() {
    let by = [4.0, 0.5, -4.0];
    let (mut own, mut rebuilt, mut docs, mut unedited) = (0, 0, 0, 0);
    for (name, bytes) in dg_files() {
        let Ok(doc) = Doc::parse(&bytes) else {
            continue;
        };
        docs += 1;
        let (mut seen_own, mut seen_rebuilt) = (false, false);
        for (index, n) in nodes(&doc).into_iter().enumerate() {
            if seen_own && seen_rebuilt {
                break;
            }
            for object in 0..n.objects.len() {
                let points = collision::own_points(n, object);
                let wanted = match &points {
                    Some(p) if !p.is_empty() && !seen_own => true,
                    None if !seen_rebuilt => false,
                    _ => continue,
                };
                let before = collision_of(n);
                let mut edited = doc.clone();
                let words = edited.move_piece(index, object, by).unwrap();
                let after = nodes(&edited)[index];
                Doc::parse(&edited.write().unwrap()).expect(&name);
                if wanted {
                    assert!(
                        words.contains("collision was moved with it"),
                        "{name}: {words}"
                    );
                    let points = points.unwrap_or_default();
                    let c = n.collision.as_ref().unwrap();
                    let is_own = |t: &Tri| {
                        t.iter().all(|p| {
                            points
                                .iter()
                                .any(|&i| c.positions[i].map(f32::to_bits) == *p)
                        })
                    };
                    let mut expected: Vec<Tri> = (before.iter())
                        .map(|t| if is_own(t) { moved(t, by) } else { *t })
                        .collect();
                    expected.sort_unstable();
                    assert_eq!(
                        collision_of(after),
                        expected,
                        "{name} node {index} object {object}"
                    );
                    seen_own = true;
                    own += 1;
                } else {
                    assert!(words.contains("only its share"), "{name}: {words}");
                    let kept = not_its_share(n, object);
                    let mut expected = kept.clone();
                    if after.objects[object].solid == Some(true) {
                        expected.extend(drawn(&after.objects[object]));
                    }
                    expected.sort_unstable();
                    assert_eq!(collision_of(after), expected, "{name} node {index}");
                    let mut deleted = doc.clone();
                    deleted.delete_piece(index, object).unwrap();
                    Doc::parse(&deleted.write().unwrap()).expect(&name);
                    assert_eq!(
                        collision_of(nodes(&deleted)[index]),
                        kept,
                        "{name} node {index}"
                    );
                    unedited += kept.len();
                    seen_rebuilt = true;
                    rebuilt += 1;
                }
                break;
            }
        }
    }
    eprintln!(
        "{docs} dungeons: a piece's own collision moved with it in {own}, a piece's share rebuilt in {rebuilt} \
         ({unedited} other collision triangles kept byte for byte)"
    );
    assert!(docs == 0 || (own > 0 && rebuilt > 0));
}

/// Every node with its octree cell (centre, half side), depth first: the root's half side from its children's step
/// (else the file's box about its centre), halving at each depth, as every real file's cells do.
fn cells(doc: &Doc) -> Vec<(&Node, [f32; 3], f32)> {
    fn walk<'a>(n: &'a Node, half: f32, out: &mut Vec<(&'a Node, [f32; 3], f32)>) {
        out.push((n, n.points[0], half));
        for c in n.children.iter().filter_map(|(_, c)| c.as_ref()) {
            walk(c, half / 2.0, out);
        }
    }
    let Some(root) = &doc.root.1 else {
        return Vec::new();
    };
    let c = root.points[0];
    let half = match root.children.iter().find_map(|(_, ch)| ch.as_ref()) {
        Some(child) => 2.0 * (child.points[0][0] - c[0]).abs(),
        None => (0..3)
            .map(|k| (c[k] - doc.bounds[0][k]).max(doc.bounds[1][k] - c[k]))
            .fold(0.0, f32::max),
    };
    let mut out = Vec::new();
    walk(root, half, &mut out);
    out
}

/// Every collision triangle of the dungeon, with the cell of the node holding it.
fn all_collision(doc: &Doc) -> Vec<(Tri, [f32; 3], f32)> {
    (cells(doc).into_iter())
        .flat_map(|(n, c, h)| collision_of(n).into_iter().map(move |t| (t, c, h)))
        .collect()
}

/// On real dungeons, the root's collision is filled and the largest piece that fits one of the root's eight cells is
/// placed solid in one: every triangle that did not fit the root lies in a node whose octree cell holds it (never an
/// unrelated node grown to it), and the client's reader reads the file. Moved, then deleted, the piece takes all of its
/// triangles along, those below the root included.
#[test]
fn an_overflowing_solid_place_on_real_dungeons_goes_only_where_the_cells_hold_it() {
    let (mut docs, mut spilled) = (0, 0);
    for (name, bytes) in dg_files() {
        let Ok(mut doc) = Doc::parse(&bytes) else {
            continue;
        };
        let Some(&(_, centre, half)) = cells(&doc).first() else {
            continue;
        };
        // The largest piece that fits one root cell.
        let Some(piece) = (doc.pieces().into_iter())
            .filter(|p| (0..3).all(|k| p.max[k] - p.min[k] < half * 0.9))
            .max_by_key(|p| p.triangles)
        else {
            continue;
        };
        if piece.triangles < 2 {
            continue;
        }
        let root = doc.root.1.as_mut().unwrap();
        // Filled to two points short of the most, every filler point at the root's centre's corner of its cell.
        root.collision = Some(Collision {
            positions: (0..65534)
                .map(|i| [centre[0] - half + i as f32 * 1e-3, centre[1], centre[2]])
                .collect(),
            indices: (0..65532).map(|i| i as u16).collect(),
        });
        let before = all_collision(&doc);
        let at = [0, 1, 2].map(|k| centre[k] - half * 0.95);
        let src = Source {
            node: piece.node,
            object: piece.object,
            mesh: None,
        };
        let words = doc
            .place_piece(None, src, at, (0, true), &HashMap::new())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(words.contains("below it"), "{name}: {words}");
        let mut had: HashMap<Tri, usize> = HashMap::new();
        before
            .iter()
            .for_each(|(t, _, _)| *had.entry(*t).or_default() += 1);
        let added: Vec<_> = (all_collision(&doc).into_iter())
            .filter(|(t, _, _)| match had.get_mut(t) {
                Some(k) if *k > 0 => {
                    *k -= 1;
                    false
                }
                _ => true,
            })
            .collect();
        let placed = drawn(doc.root.1.as_ref().unwrap().objects.last().unwrap());
        assert_eq!(added.len(), placed.len(), "{name}");
        for (t, c, h) in &added {
            let inside = t
                .iter()
                .all(|p| (0..3).all(|k| (f32::from_bits(p[k]) - c[k]).abs() <= h + 0.01));
            assert!(inside, "{name}: {t:?} outside its node's cell {c:?} {h}");
        }
        spilled += added.iter().filter(|(_, c, _)| *c != centre).count();
        Doc::parse(&doc.write().unwrap()).expect(&name);

        // Moved and deleted: none of its old triangles stay anywhere.
        let object = doc.root.1.as_ref().unwrap().objects.len() - 1;
        let old = drawn(doc.root.1.as_ref().unwrap().objects.last().unwrap());
        doc.move_piece(0, object, [half * 0.01, 0.0, 0.0])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let moved = drawn(doc.root.1.as_ref().unwrap().objects.last().unwrap());
        let now: std::collections::HashSet<Tri> =
            all_collision(&doc).into_iter().map(|(t, _, _)| t).collect();
        let moved_set: std::collections::HashSet<&Tri> = moved.iter().collect();
        assert!(
            old.iter()
                .all(|t| !now.contains(t) || moved_set.contains(t)),
            "{name}"
        );
        assert!(moved.iter().all(|t| now.contains(t)), "{name}");
        Doc::parse(&doc.write().unwrap()).expect(&name);
        doc.delete_piece(0, object).unwrap();
        let mut kept: Vec<Tri> = before.iter().map(|(t, _, _)| *t).collect();
        let mut sorted: Vec<Tri> = all_collision(&doc).into_iter().map(|(t, _, _)| t).collect();
        kept.sort_unstable();
        sorted.sort_unstable();
        assert_eq!(sorted, kept, "{name}: only the piece's triangles went");
        Doc::parse(&doc.write().unwrap()).expect(&name);
        docs += 1;
    }
    eprintln!(
        "{docs} dungeons: a solid place overflowed the root, {spilled} triangles went below it"
    );
    assert!(docs == 0 || spilled > 0);
}

/// A piece's spilled triangles are found again by matching its own triangles exactly in the nodes below it: on the
/// real files no node below a piece's holds a triangle equal to one of the piece's, so no real collision is taken.
#[test]
fn no_real_collision_below_a_piece_equals_one_of_its_triangles() {
    fn walk(n: &Node, above: &mut Vec<Tri>, found: &mut usize) {
        let len = above.len();
        let seen: std::collections::HashSet<&Tri> = above.iter().collect();
        *found += collision_of(n).iter().filter(|t| seen.contains(t)).count();
        above.extend(n.objects.iter().flat_map(drawn));
        for c in n.children.iter().filter_map(|(_, c)| c.as_ref()) {
            walk(c, above, found);
        }
        above.truncate(len);
    }
    let mut found = 0;
    for (_, bytes) in dg_files() {
        if let Some(root) = Doc::parse(&bytes).ok().and_then(|d| d.root.1) {
            walk(&root, &mut Vec::new(), &mut found);
        }
    }
    assert_eq!(found, 0);
}
