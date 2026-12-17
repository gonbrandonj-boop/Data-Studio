//! Files dragged out of the studio's window into Explorer or another program, and copied to the clipboard.
//!
//! The files are on disk already; Windows is given their paths (`CF_HDROP`) and the one thing that may be done with
//! them: copy. [`drag`] runs on the thread that owns the window the mouse was pressed in and returns when the drag ends.
//!
//! Elsewhere than Windows every call fails with [`std::io::ErrorKind::Unsupported`].

use std::io;
use std::path::PathBuf;
use std::time::Duration;

#[cfg(windows)]
#[allow(unsafe_code)]
mod win;

#[cfg(windows)]
#[doc(hidden)]
pub use win::{files_object, patiently, run_drag};

/// How a drag ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Let go over something that took the files. It may still be copying them.
    Dropped,
    /// Let go where nothing takes files.
    NotTaken,
    /// Esc, or another mouse button.
    Cancelled,
    /// The mouse button was up already: no drag was started.
    NotHeld,
}

/// How long one call into the program under the mouse may take. After that the drag ends here, whatever that program
/// does: the studio never waits for a program that hangs.
pub const PATIENCE: Duration = Duration::from_secs(5);

/// Drags the files and folders `paths` (absolute) until the mouse button is let go. Only for the thread of the window
/// the button was pressed in; that thread runs Windows' drag loop meanwhile.
pub fn drag(paths: &[PathBuf]) -> io::Result<Ended> {
    #[cfg(windows)]
    return win::drag(paths);
    #[cfg(not(windows))]
    return unsupported(paths);
}

/// Puts the files and folders `paths` (absolute) on the clipboard, to be pasted as copies. They stay there after the
/// studio ends.
pub fn copy(paths: &[PathBuf]) -> io::Result<()> {
    #[cfg(windows)]
    return win::copy(paths);
    #[cfg(not(windows))]
    return unsupported(paths);
}

#[cfg(not(windows))]
fn unsupported<T>(_paths: &[PathBuf]) -> io::Result<T> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "dragging files out needs Windows",
    ))
}

/// The bytes of a `CF_HDROP` for `paths`: the header (`DROPFILES`, its names in UTF-16), each path with its ending zero,
/// and one zero more. A path that is empty, not absolute or holds a zero is refused: the list would end at it.
#[cfg(any(windows, test))]
fn hdrop(paths: &[PathBuf]) -> io::Result<Vec<u8>> {
    use std::os::windows::ffi::OsStrExt as _;
    /// The size of `DROPFILES`, where the names start: an offset, a point and two flags, four bytes each.
    const HEADER: u32 = 20;
    let refuse = |why: String| io::Error::new(io::ErrorKind::InvalidInput, why);
    if paths.is_empty() {
        return Err(refuse("no files to drag".to_owned()));
    }
    let mut bytes = Vec::new();
    for word in [HEADER, 0, 0, 0, 1] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for path in paths {
        let name: Vec<u16> = path.as_os_str().encode_wide().collect();
        if !path.is_absolute() || name.contains(&0) {
            return Err(refuse(format!("{} is not a whole path", path.display())));
        }
        bytes.extend(name.iter().chain(&[0]).flat_map(|c| c.to_le_bytes()));
    }
    bytes.extend_from_slice(&[0, 0]);
    Ok(bytes)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_file_list_is_a_header_and_its_names_each_ended_by_a_zero() -> io::Result<()> {
        let bytes = hdrop(&[r"C:\a".into(), r"C:\é".into()])?;
        assert_eq!(bytes[..4], 20u32.to_le_bytes());
        assert_eq!(bytes[4..16], [0; 12]);
        assert_eq!(bytes[16..20], 1u32.to_le_bytes(), "names in UTF-16");
        let names: Vec<u8> = "C:\\a\0C:\\é\0\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(bytes[20..], names);
        Ok(())
    }

    #[test]
    fn a_list_that_names_no_whole_path_is_refused() {
        for paths in [
            vec![],
            vec!["a.txt".into()],
            vec!["".into()],
            vec!["C:\\a\0b".into()],
        ] {
            assert!(hdrop(&paths).is_err(), "{paths:?}");
        }
    }
}
