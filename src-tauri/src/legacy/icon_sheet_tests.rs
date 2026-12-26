//! One icon of a client's sheet replaced or saved as a PNG ([`super::icon_sheet`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::Sah;
use studio_formats::texture::import::{Image, Stored};
use studio_formats::texture::legacy_write::{Own, write_new};
use studio_formats::texture::region::{Rect, crop, read_level0};
use tauri::async_runtime::block_on;

use super::changes_tests::{copies, kept, seen};
use super::icon_sheet::{SheetCell, export_icon, icon_from_view, replace_icon};
use super::tests::{Saf, folder, refusal, state};
use crate::commands::legacy_open::open;
use crate::state::AppState;

/// A `size` x `size` opaque picture, its colours a ramp moved by `shift`.
fn picture(size: u32, shift: u8) -> Image {
    let rgba = (0..size * size)
        .flat_map(|i| {
            [
                (i % size * 3) as u8 ^ shift,
                (i / size * 3) as u8,
                shift,
                255,
            ]
        })
        .collect();
    Image {
        width: size,
        height: size,
        stored: Stored::Rgba(vec![rgba]),
        kind: "PNG".into(),
    }
}

struct Opened {
    state: AppState,
    id: u64,
    /// The sheet as the client holds it: a 64x64 DDS with its smaller levels, 4 icons across and 4 down.
    sheet: Vec<u8>,
    /// Last: removed once what the state holds open in it is let go.
    dir: tempfile::TempDir,
}

impl Opened {
    /// A client holding `interface\icon\11.dds`.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let sheet = write_new(Own::Dds, &picture(64, 0)).unwrap().bytes;
        let mut saf = Saf::default();
        let icon = saf.file(b"11.dds", &sheet);
        let index = Sah {
            version: 0,
            reserved: [0; 40],
            root: folder(
                b"",
                vec![],
                vec![folder(
                    b"interface",
                    vec![],
                    vec![folder(b"icon", vec![icon], vec![])],
                )],
            ),
            tail: vec![0; 8],
            keyed: None,
            protection: None,
        };
        let client = dir.path().join("EP");
        std::fs::create_dir_all(&client).unwrap();
        std::fs::write(client.join("data.sah"), index.to_bytes().unwrap()).unwrap();
        std::fs::write(client.join("data.saf"), saf.0).unwrap();
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &client.join("data.sah")).unwrap().id;
        Self {
            state,
            id,
            sheet,
            dir,
        }
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.path().join("mine").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn png(&self, name: &str, size: u32, shift: u8) -> PathBuf {
        self.file(
            name,
            &write_new(Own::Png, &picture(size, shift)).unwrap().bytes,
        )
    }

    fn replace(
        &self,
        cell: SheetCell,
        picture: &Path,
    ) -> crate::error::CommandResult<super::icon_sheet::IconReplaced> {
        let seen = seen(&self.state, self.id);
        block_on(replace_icon(
            &self.state,
            self.id,
            cell,
            picture,
            Some(&seen),
        ))
    }

    /// The sheet as the change list holds it: its one copy.
    fn copy(&self) -> Vec<u8> {
        let copies = copies(&self.state, self.id);
        assert_eq!(copies.len(), 1, "{copies:?}");
        std::fs::read(&copies[0]).unwrap()
    }
}

fn cell(column: u32, row: u32) -> SheetCell {
    SheetCell {
        file: "11.dds".into(),
        fallback: None,
        columns: 4,
        column,
        row,
    }
}

/// The pixels of `sheet` outside the icons at `cells`, each (column, row).
fn others(sheet: &[u8], cells: &[(u32, u32)]) -> Vec<u8> {
    let (w, _, mut rgba) = read_level0(sheet).unwrap();
    for (i, p) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let at = (i as u32 % w / 16, i as u32 / w / 16);
        if cells.contains(&at) {
            p.fill(0);
        }
    }
    rgba
}

fn icon_of(sheet: &[u8], column: u32, row: u32) -> Vec<u8> {
    let (w, _, rgba) = read_level0(sheet).unwrap();
    crop(
        &rgba,
        w,
        Rect {
            x: column * 16,
            y: row * 16,
            width: 16,
            height: 16,
        },
    )
    .unwrap()
}

/// How far two pictures of one size are apart at most, a channel.
fn apart(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap()
}

#[test]
fn an_icon_is_replaced_in_its_sheet_as_one_change_and_the_others_stay() {
    let c = Opened::new();
    let png = c.png("new.png", 16, 200);
    let did = c.replace(cell(1, 2), &png).unwrap();
    assert!(did.sheet.ends_with(r"icon\11.dds"), "{}", did.sheet);
    assert_eq!((did.width, did.height), (16, 16));
    assert_eq!(did.client.rows.len(), 1);
    assert_eq!(kept(&c.state, c.id).changes.len(), 1);
    let now = c.copy();
    assert_eq!(now.len(), c.sheet.len(), "the sheet keeps its length");
    assert_eq!(
        others(&now, &[(1, 2)]),
        others(&c.sheet, &[(1, 2)]),
        "every other icon, pixel for pixel"
    );
    let want = picture(16, 200);
    let Stored::Rgba(levels) = &want.stored else {
        unreachable!()
    };
    assert!(
        apart(&icon_of(&now, 1, 2), &levels[0]) < 40,
        "the icon reads as the new picture"
    );
    assert_ne!(icon_of(&now, 1, 2), icon_of(&c.sheet, 1, 2));
}

#[test]
fn a_second_icon_is_built_on_the_first_and_a_larger_picture_is_made_the_icons_size() {
    let c = Opened::new();
    c.replace(cell(0, 0), &c.png("a.png", 16, 90)).unwrap();
    let first = c.copy();
    let did = c.replace(cell(3, 3), &c.png("b.png", 64, 150)).unwrap();
    assert!(
        did.notes
            .iter()
            .any(|n| n.contains("The picture is 64x64: it was made 16x16")),
        "{:?}",
        did.notes
    );
    // The earlier Replace of the sheet gave way to this one, which holds both icons.
    assert_eq!(did.client.rows.len(), 1, "{:?}", did.client.rows);
    let now = c.copy();
    assert_eq!(
        icon_of(&now, 0, 0),
        icon_of(&first, 0, 0),
        "the first icon stays as it was written"
    );
    assert_eq!(
        others(&now, &[(0, 0), (3, 3)]),
        others(&c.sheet, &[(0, 0), (3, 3)])
    );
    assert_ne!(icon_of(&now, 3, 3), icon_of(&c.sheet, 3, 3));
}

#[test]
fn what_cannot_be_done_is_refused_and_nothing_is_kept() {
    let c = Opened::new();
    let png = c.png("new.png", 16, 200);
    let seen = seen(&c.state, c.id);
    let run = |cell: SheetCell, file: &Path, seen: Option<&str>| {
        refusal(block_on(replace_icon(&c.state, c.id, cell, file, seen)))
    };
    let outside = run(cell(4, 0), &png, Some(&seen));
    assert!(outside.contains("no icon at column 4"), "{outside}");
    let uneven = run(
        SheetCell {
            columns: 5,
            ..cell(0, 0)
        },
        &png,
        Some(&seen),
    );
    assert!(
        uneven.contains("not a whole number of square icons"),
        "{uneven}"
    );
    // A file that is key material by its name is refused before it is opened.
    let keyed = c.file("picture.key", b"made up, and never read");
    let key = run(cell(0, 0), &keyed, Some(&seen));
    assert!(key.contains("key material"), "{key}");
    let text = c.file("notes.txt", b"not a picture");
    let not = run(cell(0, 0), &text, Some(&seen));
    assert!(
        not.contains("notes.txt") && not.contains("not a picture"),
        "{not}"
    );
    let gone = run(
        cell(0, 0),
        &c.dir.path().join("mine").join("missing.png"),
        Some(&seen),
    );
    assert!(gone.contains("missing.png"), "{gone}");
    let stale = run(cell(0, 0), &png, Some(&"0".repeat(64)));
    assert!(!stale.is_empty());
    let unseen = run(cell(0, 0), &png, None);
    assert!(unseen.contains("index was not given"), "{unseen}");
    for name in [r"..\x.dds", "a/b.dds", ""] {
        let left = run(
            SheetCell {
                file: name.into(),
                ..cell(0, 0)
            },
            &png,
            Some(&seen),
        );
        assert!(left.contains("Invalid asset path component"), "{left}");
    }
    let missing = run(
        SheetCell {
            file: "99.dds".into(),
            ..cell(0, 0)
        },
        &png,
        Some(&seen),
    );
    assert!(missing.contains("is not in this client"), "{missing}");
    assert!(copies(&c.state, c.id).is_empty(), "nothing was kept");
    assert!(kept(&c.state, c.id).changes.is_empty());
    // The same picture again changes nothing more.
    c.replace(cell(0, 0), &png).unwrap();
    let again = run(cell(0, 0), &png, Some(&seen));
    assert!(again.contains("already is this picture"), "{again}");
    assert_eq!(kept(&c.state, c.id).changes.len(), 1);
}

#[test]
fn an_icon_is_saved_as_a_png_of_its_own_size_and_never_into_a_client() {
    let c = Opened::new();
    let to = c.dir.path().join("out").join("icon.png");
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    let size = block_on(export_icon(&c.state, c.id, cell(2, 1), &to)).unwrap();
    let png = std::fs::read(&to).unwrap();
    assert_eq!(png.len(), size);
    let (w, h, rgba) = read_level0(&png).unwrap();
    assert_eq!((w, h), (16, 16));
    assert_eq!(rgba, icon_of(&c.sheet, 2, 1));
    // As it is now: a replaced icon is the one saved.
    c.replace(cell(2, 1), &c.png("new.png", 16, 200)).unwrap();
    block_on(export_icon(&c.state, c.id, cell(2, 1), &to)).unwrap();
    assert_eq!(
        read_level0(&std::fs::read(&to).unwrap()).unwrap().2,
        icon_of(&c.copy(), 2, 1)
    );
    let inside = c.dir.path().join("EP").join("icon.png");
    let e = refusal(block_on(export_icon(&c.state, c.id, cell(2, 1), &inside)));
    assert!(!e.is_empty() && !inside.exists(), "{e}");
}

/// A model's view as the page sends it: `side` pixels square, see-through but for a disc of one colour in its middle.
fn view(side: u32, colour: [u8; 3]) -> Vec<u8> {
    let middle = (side as f32 - 1.0) / 2.0;
    (0..side * side)
        .flat_map(|i| {
            let (x, y) = ((i % side) as f32 - middle, (i / side) as f32 - middle);
            let inside = (x * x + y * y).sqrt() < side as f32 * 0.4;
            let [r, g, b] = colour;
            // What is not drawn is black and clear, as the page's picture has it.
            if inside { [r, g, b, 255] } else { [0; 4] }
        })
        .collect()
}

#[test]
fn an_icon_is_made_from_a_models_view_at_the_icons_size_and_the_others_stay() {
    let c = Opened::new();
    let seen = seen(&c.state, c.id);
    let did = block_on(icon_from_view(
        &c.state,
        c.id,
        cell(2, 1),
        128,
        view(128, [220, 40, 40]),
        Some(&seen),
    ))
    .unwrap();
    assert_eq!((did.width, did.height), (16, 16));
    assert_eq!(kept(&c.state, c.id).changes.len(), 1);
    assert!(
        did.notes.iter().all(|n| !n.contains("128x128")),
        "the view's own size is no news: {:?}",
        did.notes
    );
    let now = c.copy();
    assert_eq!(now.len(), c.sheet.len());
    assert_eq!(
        others(&now, &[(2, 1)]),
        others(&c.sheet, &[(2, 1)]),
        "every other icon, pixel for pixel"
    );
    // The same view again is the icon already: refused, and the list keeps its one change.
    let again = refusal(block_on(icon_from_view(
        &c.state,
        c.id,
        cell(2, 1),
        128,
        view(128, [220, 40, 40]),
        Some(&seen),
    )));
    assert!(again.contains("already is this picture"), "{again}");
    assert_eq!(kept(&c.state, c.id).changes.len(), 1);
    // The disc's middle is its colour, and no black from the clear pixels around it shows at its rim.
    let icon = icon_of(&now, 2, 1);
    let at = |x: usize, y: usize| &icon[(y * 16 + x) * 4..][..4];
    let middle = at(8, 8);
    assert!(
        middle[0] > 180 && middle[1] < 90 && middle[2] < 90,
        "{middle:?}"
    );
    for pixel in icon.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        assert!(pixel[0] > 150, "a dark rim: {pixel:?}");
    }
}

#[test]
fn a_view_that_is_not_whole_or_shows_nothing_is_refused_and_nothing_is_kept() {
    let c = Opened::new();
    let seen = seen(&c.state, c.id);
    let make = |side: u32, rgba: Vec<u8>, cell: SheetCell| {
        block_on(icon_from_view(
            &c.state,
            c.id,
            cell,
            side,
            rgba,
            Some(&seen),
        ))
    };
    let short = refusal(make(128, vec![255; 100], cell(0, 0)));
    assert!(short.contains("did not arrive whole"), "{short}");
    let huge = refusal(make(0, Vec::new(), cell(0, 0)));
    assert!(huge.contains("did not arrive whole"), "{huge}");
    let large = refusal(make(600, vec![255; 600 * 600 * 4], cell(0, 0)));
    assert!(large.contains("did not arrive whole"), "{large}");
    let empty = refusal(make(64, vec![0; 64 * 64 * 4], cell(0, 0)));
    assert!(
        empty.contains("Nothing of the model is in the picture"),
        "{empty}"
    );
    // An icon the sheet does not hold.
    assert!(make(64, view(64, [9, 200, 9]), cell(7, 0)).is_err());
    assert!(kept(&c.state, c.id).changes.is_empty());
}
