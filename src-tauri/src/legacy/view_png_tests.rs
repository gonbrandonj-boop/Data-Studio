//! A model's view saved as a PNG ([`super`]): what is written reads back as it was sent, and nothing else is touched.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::texture::region::read_level0;
use tauri::async_runtime::block_on;

use super::super::tests::{refusal, state};
use super::*;

/// A square as the page sends it: clear around a disc, the disc's rim partly see-through, and colour left in the
/// clear pixels as a careless sender might leave it.
fn view(side: u32) -> Vec<u8> {
    let middle = (side as f32 - 1.0) / 2.0;
    (0..side * side)
        .flat_map(|i| {
            let (x, y) = ((i % side) as f32 - middle, (i / side) as f32 - middle);
            let far = (x * x + y * y).sqrt() / (side as f32 * 0.4);
            match far {
                f if f < 0.9 => [200, 60, 20, 255],
                f if f < 1.0 => [200, 60, 20, 128],
                _ => [9, 9, 9, 0],
            }
        })
        .collect()
}

#[test]
fn the_view_is_written_as_a_png_that_reads_back_with_its_alpha_and_clear_pixels_hold_no_colour() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let to = dir.path().join("out").join("sword.PNG");
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    for side in [16u32, 64, 512] {
        let sent = view(side);
        let saved = block_on(view_png(&state, side, sent.clone(), &to)).unwrap();
        let file = std::fs::read(&to).unwrap();
        assert_eq!((saved.bytes, saved.side), (file.len(), side));
        let (w, h, rgba) = read_level0(&file).unwrap();
        assert_eq!((w, h), (side, side));
        let (mut clear, mut partly) = (0, 0);
        for (got, was) in rgba.as_chunks::<4>().0.iter().zip(sent.as_chunks::<4>().0) {
            match was[3] {
                0 => {
                    assert_eq!(got, &[0; 4], "a clear pixel holds no colour");
                    clear += 1;
                }
                a => {
                    assert_eq!(got, was, "a drawn pixel is as it was sent");
                    partly += usize::from(a != 255);
                }
            }
        }
        assert_eq!((saved.clear, saved.partly), (clear, partly));
        assert!(clear > 0 && partly > 0);
    }
    // A file that was there is replaced whole: the last one written is a 512 one and nothing lies beside it.
    let names: Vec<_> = std::fs::read_dir(to.parent().unwrap())
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    assert_eq!(names, ["sword.PNG"]);
}

#[test]
fn what_is_no_whole_picture_or_no_png_name_writes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let to = dir.path().join("icon.png");
    let none = |r: CommandResult<ViewSaved>, at: &Path| {
        let said = refusal(r);
        assert!(
            said.contains("No file was written") || said.contains("no file was written"),
            "{said}"
        );
        assert!(!at.exists());
        said
    };
    // Too few bytes for its side, a side of 0, a side larger than is taken.
    none(
        block_on(view_png(&state, 16, vec![0; 16 * 16 * 4 - 1], &to)),
        &to,
    );
    none(block_on(view_png(&state, 0, Vec::new(), &to)), &to);
    let big = MAX_SIDE + 1;
    none(
        block_on(view_png(
            &state,
            big,
            vec![255; (big * big * 4) as usize],
            &to,
        )),
        &to,
    );
    // Nothing drawn.
    let said = none(
        block_on(view_png(&state, 16, vec![0; 16 * 16 * 4], &to)),
        &to,
    );
    assert!(said.starts_with("Nothing of the model"), "{said}");
    // Another kind of name: a file of that name is never written over with a picture.
    let other = dir.path().join("item.dds");
    std::fs::write(&other, b"as it was").unwrap();
    let said = refusal(block_on(view_png(&state, 16, view(16), &other)));
    assert!(said.contains(".png"), "{said}");
    assert_eq!(std::fs::read(&other).unwrap(), b"as it was");
    let bare = dir.path().join("icon");
    none(block_on(view_png(&state, 16, view(16), &bare)), &bare);
    // A folder that is not there: said, and nothing is left behind.
    let gone = dir.path().join("no-such-folder").join("icon.png");
    assert!(block_on(view_png(&state, 16, view(16), &gone)).is_err());
    assert!(!gone.exists() && !gone.parent().unwrap().exists());
}
