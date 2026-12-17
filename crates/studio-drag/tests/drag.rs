//! Windows' own drag loop and clipboard, on a window station of their own: the mouse, the screen and the clipboard of
//! whoever runs the tests are never touched. Such a station has no mouse, so no drag there finds a window under it: what
//! a program gets that takes the files is tested by giving them to a drop target in another apartment, as OLE does. A
//! drop on Explorer itself only a person can try.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    let apart = win::apart();
    for (name, test) in win::TESTS {
        // Each on a thread of its own: OLE and a thread's desktop are per thread.
        let ended = std::thread::spawn(move || {
            apart.enter();
            test()
        })
        .join();
        assert!(ended.is_ok(), "{name} failed");
        println!("test {name} ... ok");
    }
    println!(
        "\ntest result: ok. {} passed; 0 failed; 0 ignored",
        win::TESTS.len()
    );
}

#[cfg(windows)]
#[allow(unsafe_code, clippy::unwrap_used, clippy::undocumented_unsafe_blocks)]
mod win {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use studio_drag::{Ended, copy, drag, files_object, patiently, run_drag};
    use windows::Win32::Foundation::{HGLOBAL, LPARAM, POINTL, RPC_E_CALL_CANCELED, S_OK, WPARAM};
    use windows::Win32::System::Com::Marshal::CoMarshalInterThreadInterfaceInStream;
    use windows::Win32::System::Com::StructuredStorage::CoGetInterfaceAndReleaseStream;
    use windows::Win32::System::Com::{
        DVASPECT_CONTENT, FORMATETC, IDataObject, IStream, TYMED_HGLOBAL,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::{
        CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, IDropTarget, IDropTarget_Impl,
        OleInitialize,
    };
    use windows::Win32::System::StationsAndDesktops::{
        CreateDesktopW, CreateWindowStationW, DESKTOP_CONTROL_FLAGS, GetThreadDesktop, HDESK,
        SetProcessWindowStation, SetThreadDesktop,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    use windows::Win32::UI::Shell::{
        CFSTR_PREFERREDDROPEFFECT, DragQueryFileW, HDROP, IDataObjectAsyncCapability,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, WM_KEYDOWN, WM_LBUTTONUP,
        WM_MOUSEMOVE,
    };
    use windows_core::{IUnknown, Interface as _, PCWSTR, Ref, Result, implement, w};

    pub const TESTS: [(&str, fn()); 6] = [
        (
            "the_data_is_a_file_list_to_copy",
            the_data_is_a_file_list_to_copy,
        ),
        (
            "another_program_reads_the_files_dropped_on_it",
            another_program_reads_the_files_dropped_on_it,
        ),
        ("a_program_that_hangs_is_left", a_program_that_hangs_is_left),
        (
            "a_drag_ends_as_the_mouse_and_the_keys_say",
            a_drag_ends_as_the_mouse_and_the_keys_say,
        ),
        (
            "no_drag_starts_with_the_button_up",
            no_drag_starts_with_the_button_up,
        ),
        (
            "the_clipboard_keeps_the_files_after_the_copy",
            the_clipboard_keeps_the_files_after_the_copy,
        ),
    ];

    const ALL_ACCESS: u32 = 0x1000_0000;

    #[derive(Clone, Copy)]
    pub struct Apart(isize);

    /// Moves this process to a window station of its own, which has its own clipboard, with a desktop nobody sees.
    pub fn apart() -> Apart {
        unsafe {
            let station = CreateWindowStationW(PCWSTR::null(), 0, ALL_ACCESS, None).unwrap();
            SetProcessWindowStation(station).unwrap();
            let desktop = CreateDesktopW(
                w!("drag-test"),
                PCWSTR::null(),
                None,
                DESKTOP_CONTROL_FLAGS(0),
                ALL_ACCESS,
                None,
            )
            .unwrap();
            Apart(desktop.0 as isize)
        }
    }

    impl Apart {
        pub fn enter(self) {
            unsafe { SetThreadDesktop(HDESK(self.0 as _)) }.unwrap();
        }
    }

    fn here() -> Apart {
        Apart(unsafe { GetThreadDesktop(GetCurrentThreadId()) }.unwrap().0 as isize)
    }

    fn paths() -> Vec<PathBuf> {
        vec![r"C:\x\Item.SData".into(), r"C:\x\Wörld".into()]
    }

    fn listed(list: HGLOBAL) -> Vec<PathBuf> {
        let list = HDROP(list.0);
        unsafe {
            (0..DragQueryFileW(list, u32::MAX, None))
                .map(|i| {
                    let mut name = vec![0; DragQueryFileW(list, i, None) as usize + 1];
                    let n = DragQueryFileW(list, i, Some(&mut name)) as usize;
                    OsString::from_wide(&name[..n]).into()
                })
                .collect()
        }
    }

    fn format(format: u16) -> FORMATETC {
        FORMATETC {
            cfFormat: format,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        }
    }

    fn files_in(object: &IDataObject) -> Vec<PathBuf> {
        unsafe { listed(object.GetData(&format(CF_HDROP.0)).unwrap().u.hGlobal) }
    }

    fn number(block: HGLOBAL) -> u32 {
        unsafe {
            let value = *GlobalLock(block).cast::<u32>();
            let _ = GlobalUnlock(block);
            value
        }
    }

    fn preferred() -> u16 {
        unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) as u16 }
    }

    fn the_data_is_a_file_list_to_copy() {
        unsafe { OleInitialize(None) }.unwrap();
        let object = files_object(&paths()).unwrap();
        assert_eq!(files_in(&object), paths());
        let effect = unsafe { object.GetData(&format(preferred())).unwrap().u.hGlobal };
        assert_eq!(number(effect), DROPEFFECT_COPY.0);
        unsafe {
            assert_eq!(object.QueryGetData(&format(CF_HDROP.0)), S_OK);
            assert_ne!(
                object.QueryGetData(&format(CF_UNICODETEXT.0)),
                S_OK,
                "no text"
            );
        }
        // One object behind every interface: the same identity whichever it is asked through.
        let shared: IDataObjectAsyncCapability = object.cast().unwrap();
        assert_eq!(
            object.cast::<IUnknown>().unwrap(),
            shared.cast::<IUnknown>().unwrap()
        );
        assert!(object.cast::<IDropTarget>().is_err());
    }

    /// Another program's drop target: it tells what a drop gave it, and hangs when a drag leaves it.
    // Not agile, or COM would call it on the thread that asks.
    #[implement(IDropTarget, Agile = false)]
    struct Target(mpsc::Sender<(DROPEFFECT, Vec<PathBuf>)>);

    impl IDropTarget_Impl for Target_Impl {
        fn DragEnter(
            &self,
            _: Ref<'_, IDataObject>,
            _: MODIFIERKEYS_FLAGS,
            _: &POINTL,
            _: *mut DROPEFFECT,
        ) -> Result<()> {
            Ok(())
        }
        fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, _: *mut DROPEFFECT) -> Result<()> {
            Ok(())
        }
        fn DragLeave(&self) -> Result<()> {
            std::thread::sleep(Duration::from_secs(12));
            Ok(())
        }
        fn Drop(
            &self,
            object: Ref<'_, IDataObject>,
            _: MODIFIERKEYS_FLAGS,
            _: &POINTL,
            effect: *mut DROPEFFECT,
        ) -> Result<()> {
            let files = files_in(object.as_ref().unwrap());
            self.0.send((unsafe { *effect }, files)).unwrap();
            Ok(())
        }
    }

    /// A [`Target`] on a thread of its own, called from this one through COM, as one of another program is.
    fn target() -> (IDropTarget, mpsc::Receiver<(DROPEFFECT, Vec<PathBuf>)>) {
        unsafe { OleInitialize(None) }.unwrap();
        let (tell, told) = mpsc::channel();
        let (give, got) = mpsc::channel();
        let desktop = here();
        std::thread::spawn(move || unsafe {
            desktop.enter();
            OleInitialize(None).unwrap();
            let target: IDropTarget = Target(tell).into();
            let stream = CoMarshalInterThreadInterfaceInStream(&IDropTarget::IID, &target).unwrap();
            give.send(stream.into_raw() as usize).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        });
        // The call releases the stream itself.
        let stream =
            std::mem::ManuallyDrop::new(unsafe { IStream::from_raw(got.recv().unwrap() as _) });
        let target = unsafe { CoGetInterfaceAndReleaseStream(&*stream) }.unwrap();
        (target, told)
    }

    fn another_program_reads_the_files_dropped_on_it() {
        let (target, told) = target();
        let object = files_object(&paths()).unwrap();
        let mut effect = DROPEFFECT_COPY;
        unsafe {
            target.Drop(
                &object,
                MODIFIERKEYS_FLAGS(0),
                POINTL::default(),
                &mut effect,
            )
        }
        .unwrap();
        assert_eq!(told.recv().unwrap(), (DROPEFFECT_COPY, paths()));
    }

    fn a_program_that_hangs_is_left() {
        let (target, _told) = target();
        let began = Instant::now();
        let answer = patiently(Duration::from_secs(1), || unsafe { target.DragLeave() }).unwrap();
        let took = began.elapsed();
        assert_eq!(answer.unwrap_err().code(), RPC_E_CALL_CANCELED);
        assert!(
            took >= Duration::from_millis(900) && took < Duration::from_secs(10),
            "{took:?}"
        );
    }

    /// What the mouse or keyboard would say, posted to this thread alone, a moment apart: the drag starts meanwhile.
    fn drag_with(messages: &'static [(u32, usize)]) -> Ended {
        unsafe { OleInitialize(None) }.unwrap();
        let me = unsafe { GetCurrentThreadId() };
        std::thread::spawn(move || {
            for &(message, keys) in messages {
                std::thread::sleep(Duration::from_millis(100));
                unsafe { PostThreadMessageW(me, message, WPARAM(keys), LPARAM(0)) }.unwrap();
            }
        });
        run_drag(&files_object(&paths()).unwrap()).unwrap()
    }

    const HELD: (u32, usize) = (WM_MOUSEMOVE, MK_LBUTTON.0 as usize);

    fn a_drag_ends_as_the_mouse_and_the_keys_say() {
        const LET_GO: &[(u32, usize)] = &[HELD, HELD, (WM_LBUTTONUP, 0)];
        const ESCAPE: &[(u32, usize)] = &[HELD, (WM_KEYDOWN, VK_ESCAPE.0 as usize)];
        const RIGHT: &[(u32, usize)] = &[HELD, (WM_MOUSEMOVE, HELD.1 | MK_RBUTTON.0 as usize)];
        const UP_BEFORE: &[(u32, usize)] = &[(WM_MOUSEMOVE, 0)];
        assert_eq!(
            drag_with(LET_GO),
            Ended::NotTaken,
            "there is nothing under it"
        );
        assert_eq!(drag_with(ESCAPE), Ended::Cancelled);
        assert_eq!(drag_with(RIGHT), Ended::Cancelled);
        assert_eq!(drag_with(UP_BEFORE), Ended::Cancelled);
    }

    fn no_drag_starts_with_the_button_up() {
        assert_eq!(drag(&paths()).unwrap(), Ended::NotHeld);
        assert!(drag(&[]).is_err());
    }

    fn the_clipboard_keeps_the_files_after_the_copy() {
        let desktop = here();
        std::thread::spawn(move || {
            desktop.enter();
            copy(&paths()).unwrap();
        })
        .join()
        .unwrap();
        // The thread that copied is gone, as the studio may be.
        unsafe {
            OpenClipboard(None).unwrap();
            let list = GetClipboardData(CF_HDROP.0.into()).unwrap();
            assert_eq!(listed(HGLOBAL(list.0)), paths());
            let effect = GetClipboardData(preferred().into()).unwrap();
            assert_eq!(number(HGLOBAL(effect.0)), DROPEFFECT_COPY.0);
            CloseClipboard().unwrap();
        }
    }
}
