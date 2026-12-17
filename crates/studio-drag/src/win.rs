//! The Win32 side: every `unsafe` of this crate. The data object and the drag loop are Windows' own; the COM objects made
//! here, [`Source`] and [`Patience`], only compare numbers in their methods, so no panic can cross the border.

use std::cell::Cell;
use std::io;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, E_UNEXPECTED, GlobalFree,
    HGLOBAL, S_OK,
};
use windows::Win32::Media::Audio::{CoRegisterMessageFilter, IMessageFilter, IMessageFilter_Impl};
use windows::Win32::Media::HTASK;
use windows::Win32::System::Com::{
    DVASPECT_CONTENT, FORMATETC, IDataObject, INTERFACEINFO, PENDINGMSG_CANCELCALL,
    PENDINGMSG_WAITDEFPROCESS, SERVERCALL_ISHANDLED, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, IDropSource,
    IDropSource_Impl, OleFlushClipboard, OleInitialize, OleSetClipboard, OleUninitialize,
};
use windows::Win32::System::SystemServices::{
    MK_LBUTTON, MK_MBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{
    CFSTR_PREFERREDDROPEFFECT, IDataObjectAsyncCapability, SHCreateDataObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, KillTimer, SM_SWAPBUTTON, SetTimer,
};
use windows_core::{BOOL, HRESULT, Interface as _, implement};

use crate::{Ended, PATIENCE, hdrop};

/// OLE on this thread, until dropped. Not `Send`: it ends on the thread it began on.
struct Ole(PhantomData<*const ()>);

impl Ole {
    fn start() -> io::Result<Self> {
        // SAFETY: the argument is reserved and left out; `Drop` gives back each success (also "was started already").
        unsafe { OleInitialize(None) }?;
        Ok(Self(PhantomData))
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        // SAFETY: pairs with the success in `start`, on the same thread as `Ole` is not `Send`.
        unsafe { OleUninitialize() }
    }
}

/// `bytes` in a new block of movable global memory, which clipboard formats are passed in.
fn global(bytes: &[u8]) -> io::Result<HGLOBAL> {
    // SAFETY: a new block; it is locked only here, `bytes.len()` bytes are written into a block of that size (never 0:
    // both callers have a header or a number), and it is freed if it cannot be locked.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let to = GlobalLock(block).cast::<u8>();
        if to.is_null() {
            let why = io::Error::last_os_error();
            let _ = GlobalFree(Some(block));
            return Err(why);
        }
        to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        // It answers "not locked any more" as an error of code 0.
        let _ = GlobalUnlock(block);
        Ok(block)
    }
}

/// Gives `object` the clipboard format `format` with `bytes`.
fn put(object: &IDataObject, format: u16, bytes: &[u8]) -> io::Result<()> {
    let what = FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let block = global(bytes)?;
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: block },
        pUnkForRelease: ManuallyDrop::new(None),
    };
    // SAFETY: both structs outlive the call and say what the block is. With `true` the object owns the block on success;
    // on a failure it is still ours and is freed, once.
    unsafe {
        if let Err(why) = object.SetData(&what, &medium, true) {
            let _ = GlobalFree(Some(block));
            return Err(why.into());
        }
    }
    Ok(())
}

/// The shell's data object holding the list of `paths` and the wish that they are copied. OLE must be started.
#[doc(hidden)]
pub fn files_object(paths: &[PathBuf]) -> io::Result<IDataObject> {
    let list = hdrop(paths)?;
    // SAFETY: no folder, no items and no inner object: an empty object of the shell's, returned with its reference.
    let object: IDataObject = unsafe { SHCreateDataObject(None, None, None) }?;
    put(&object, CF_HDROP.0, &list)?;
    // SAFETY: a constant text ended by a zero.
    let effect = unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) };
    if effect == 0 {
        return Err(io::Error::last_os_error());
    }
    let effect = u16::try_from(effect).map_err(io::Error::other)?;
    put(&object, effect, &DROPEFFECT_COPY.0.to_le_bytes())?;
    Ok(object)
}

/// Says when a drag ends: Esc or another mouse button cancels it, letting the button go drops. A button that is up at
/// the first look was let go before the drag began, so nothing is dropped.
#[implement(IDropSource)]
struct Source {
    began: Cell<bool>,
}

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        let down = |button| keys & button != MODIFIERKEYS_FLAGS(0);
        let began = self.began.replace(true);
        // With the buttons swapped, Windows still calls the main one the left here.
        if escape.as_bool() || down(MK_RBUTTON) || down(MK_MBUTTON) {
            DRAGDROP_S_CANCEL
        } else if down(MK_LBUTTON) {
            S_OK
        } else if began {
            DRAGDROP_S_DROP
        } else {
            DRAGDROP_S_CANCEL
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Ends a call into another program that lasts longer than it ([`PATIENCE`]).
#[implement(IMessageFilter)]
struct Patience(Duration);

impl IMessageFilter_Impl for Patience_Impl {
    fn HandleInComingCall(&self, _: u32, _: HTASK, _: u32, _: *const INTERFACEINFO) -> u32 {
        SERVERCALL_ISHANDLED.0 as u32
    }

    fn RetryRejectedCall(&self, _: HTASK, _: u32, _: u32) -> u32 {
        u32::MAX // give the call up
    }

    fn MessagePending(&self, _: HTASK, waited_ms: u32, _: u32) -> u32 {
        let over = u128::from(waited_ms) >= self.0.as_millis();
        (if over {
            PENDINGMSG_CANCELCALL
        } else {
            PENDINGMSG_WAITDEFPROCESS
        })
        .0 as u32
    }
}

/// [`Patience`] on this thread, until dropped; the filter from before is put back.
struct Patient {
    before: Option<IMessageFilter>,
    timer: usize,
}

impl Patient {
    fn start(patience: Duration) -> io::Result<Self> {
        let filter: IMessageFilter = Patience(patience).into();
        let mut before = None;
        // SAFETY: the filter is alive for the call, which takes its own reference; `before` is a place for the old one.
        unsafe { CoRegisterMessageFilter(&filter, Some(&mut before)) }?;
        // OLE asks the filter only when a message comes in: this timer sees to it that one does.
        // SAFETY: a timer of this thread, with no window and no function to call.
        let timer = unsafe { SetTimer(None, 0, 250, None) };
        Ok(Self { before, timer })
    }
}

impl Drop for Patient {
    fn drop(&mut self) {
        // SAFETY: the timer and the filter are this thread's: `start` made them in the same function that drops this.
        unsafe {
            let _ = KillTimer(None, self.timer);
            let _ = CoRegisterMessageFilter(self.before.as_ref(), None);
        }
    }
}

/// Runs `calls`, in which no call into another program lasts much longer than `patience`.
#[doc(hidden)]
pub fn patiently<T>(patience: Duration, calls: impl FnOnce() -> T) -> io::Result<T> {
    let _patient = Patient::start(patience)?;
    Ok(calls())
}

/// Drags `object` until it is let go or cancelled; copying is all it allows.
#[doc(hidden)]
pub fn run_drag(object: &IDataObject) -> io::Result<Ended> {
    if let Ok(object) = object.cast::<IDataObjectAsyncCapability>() {
        // Explorer then copies on a thread of its own, and the drag ends as soon as the button is let go.
        // SAFETY: a live interface of `object`.
        unsafe { object.SetAsyncMode(true) }?;
    }
    let mut done = DROPEFFECT_NONE;
    let source: IDropSource = Source {
        began: Cell::new(false),
    }
    .into();
    // SAFETY: both objects are alive for the whole call and `done` is a place for the answer. OLE is started on this
    // thread, or the call says so.
    let dragged = || unsafe { DoDragDrop(object, &source, DROPEFFECT_COPY, &mut done) };
    let how = patiently(PATIENCE, dragged)?;
    match how {
        DRAGDROP_S_CANCEL => Ok(Ended::Cancelled),
        DRAGDROP_S_DROP if done == DROPEFFECT_NONE => Ok(Ended::NotTaken),
        DRAGDROP_S_DROP => Ok(Ended::Dropped),
        _ => Err(
            windows_core::Error::from_hresult(if how.is_err() { how } else { E_UNEXPECTED }).into(),
        ),
    }
}

/// Whether the main mouse button is down now.
fn held() -> bool {
    // SAFETY: both calls only read the state of the mouse.
    unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let button = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(i32::from(button.0)) < 0
    }
}

pub(crate) fn drag(paths: &[PathBuf]) -> io::Result<Ended> {
    let _ole = Ole::start()?;
    let object = files_object(paths)?;
    if !held() {
        return Ok(Ended::NotHeld);
    }
    run_drag(&object)
}

pub(crate) fn copy(paths: &[PathBuf]) -> io::Result<()> {
    let _ole = Ole::start()?;
    let object = files_object(paths)?;
    // SAFETY: the object is alive for both calls; the second has Windows keep the data itself and let go of the object.
    unsafe {
        OleSetClipboard(&object)?;
        OleFlushClipboard()?;
    }
    Ok(())
}
