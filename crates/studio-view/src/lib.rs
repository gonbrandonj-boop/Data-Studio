//! The game view's picture in the studio window: the view tool draws into two
//! Direct3D 11 textures shared with NT handles and keyed mutexes; [`Compositor`] opens them on the same graphics card,
//! copies the newest into a composition swap chain and shows it with DirectComposition in the window's behind layer
//! (under the page's child window, `topmost = false`). Keyed mutex order (the view protocol): the tool
//! `AcquireSync(0)`, draws, `ReleaseSync(1)`; the studio `AcquireSync(1)` for at most 100 ms, copies, `ReleaseSync(0)`.
//!
//! Every Windows call is in `win.rs`, the one file of the studio that may lift Rust's memory checks. A [`Compositor`]
//! holds DirectComposition objects, so it is not `Send`: make it on the thread that uses it. Other systems build the
//! crate, and every call there answers that the game view runs on Windows only.

use std::fmt;

#[cfg(windows)]
mod win;

/// A box in the window's client area, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewError {
    /// A Windows call failed, in Windows' words.
    Windows(String),
    /// [`Compositor::show`] before [`Compositor::open_frames`].
    NotOpen,
    /// A slot other than 0 or 1.
    BadSlot,
    /// The tool still held the slot after 100 ms: the frame is skipped, never waited on.
    Busy,
}

impl fmt::Display for ViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ViewError::Windows(why) => write!(f, "the game view's picture failed: {why}"),
            ViewError::NotOpen => f.write_str("the game view has no frames open"),
            ViewError::BadSlot => f.write_str("a frame slot is 0 or 1"),
            ViewError::Busy => f.write_str("the view tool still holds that frame"),
        }
    }
}

impl std::error::Error for ViewError {}

/// The picture of one window: a D3D11 device on the tool's graphics card, a composition swap chain (R8G8B8A8) and a
/// DirectComposition visual in the window's behind layer, hidden until the first frame is shown.
pub struct Compositor {
    inner: win::Compositor,
}

impl Compositor {
    /// `hwnd`: a window of this process; `luid`: the graphics card the tool draws on (its `hello`), high part in the
    /// top 32 bits.
    pub fn new(hwnd: isize, luid: u64) -> Result<Self, ViewError> {
        win::Compositor::new(hwnd, luid).map(|inner| Self { inner })
    }

    /// Puts the picture on `rect`; the frame shown is stretched to fill it until a frame of that size comes.
    pub fn place(&mut self, rect: Rect) -> Result<(), ViewError> {
        self.inner.place(rect)
    }

    /// Opens the tool's two slots: `child` is the tool's process handle, `handles` its NT handle values (in the tool's
    /// process), each a `width` x `height` R8G8B8A8 texture with a keyed mutex. The frame shown stays until the next.
    pub fn open_frames(
        &mut self,
        child: isize,
        handles: [u64; 2],
        width: u32,
        height: u32,
    ) -> Result<(), ViewError> {
        self.inner.open_frames(child, handles, width, height)
    }

    /// Shows slot `slot`: key 1 within 100 ms (else `Busy`), copy, key 0 back to the tool, present, commit.
    pub fn show(&mut self, slot: u8) -> Result<(), ViewError> {
        if slot > 1 {
            return Err(ViewError::BadSlot);
        }
        self.inner.show(slot)
    }

    /// Gives slot `slot` back to the tool without showing it (a stale frame): key 1 within 100 ms (else `Busy`), key 0
    /// back, nothing copied or presented. Every frame event ends in exactly one `show` or `skip`, or its slot stays
    /// with the studio and the tool runs out of slots.
    pub fn skip(&mut self, slot: u8) -> Result<(), ViewError> {
        if slot > 1 {
            return Err(ViewError::BadSlot);
        }
        self.inner.skip(slot)
    }

    /// The last frame shown, RGBA rows top to bottom (empty when none was shown or it cannot be read).
    #[cfg(feature = "test-support")]
    pub fn read_back(&self) -> Vec<u8> {
        self.inner.read_back()
    }
}

/// The LUID of WARP (the software graphics card), as the tool started with `--warp` reports it.
#[cfg(all(windows, feature = "test-support"))]
pub use win::warp_luid;

/// For the tests: the tool's side (two shared slots, drawn as the protocol says) and a hidden window of this process.
#[cfg(all(windows, feature = "test-support"))]
pub use win::{Producer, TestWindow};

#[cfg(not(windows))]
mod win {
    use crate::{Rect, ViewError};

    fn windows_only() -> ViewError {
        ViewError::Windows("Windows only".into())
    }

    /// Never made: [`Compositor::new`] is the only way in.
    pub enum Compositor {}

    impl Compositor {
        pub fn new(_: isize, _: u64) -> Result<Self, ViewError> {
            Err(windows_only())
        }
        pub fn place(&mut self, _: Rect) -> Result<(), ViewError> {
            match *self {}
        }
        pub fn open_frames(
            &mut self,
            _: isize,
            _: [u64; 2],
            _: u32,
            _: u32,
        ) -> Result<(), ViewError> {
            match *self {}
        }
        pub fn show(&mut self, _: u8) -> Result<(), ViewError> {
            match *self {}
        }
        pub fn skip(&mut self, _: u8) -> Result<(), ViewError> {
            match *self {}
        }
        #[cfg(feature = "test-support")]
        pub fn read_back(&self) -> Vec<u8> {
            match *self {}
        }
    }
}
