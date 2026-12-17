//! Every Windows call of the crate: Direct3D 11 (11.1 for `OpenSharedResource1`), DXGI and DirectComposition. The only
//! file of the studio allowed `unsafe`; each block says why it holds.
#![allow(unsafe_code)]

use windows::Win32::Foundation::{
    CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, HMODULE, HWND, LUID,
    WAIT_ABANDONED, WAIT_TIMEOUT,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_FLAG, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11CreateDevice,
    ID3D11Device, ID3D11Device1, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_NOT_FOUND, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory1, IDXGIFactory2,
    IDXGIKeyedMutex, IDXGISwapChain1,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::Interface;

use crate::{Rect, ViewError};

/// The view protocol: the studio waits at most this long for key 1.
const SHOW_WAIT_MS: u32 = 100;

impl From<windows::core::Error> for ViewError {
    fn from(e: windows::core::Error) -> Self {
        ViewError::Windows(e.to_string())
    }
}

/// The tool's two slots as this device opened them, and the last frame shown (ours; the slot goes back at once).
struct Frames {
    slots: [(ID3D11Texture2D, IDXGIKeyedMutex); 2],
    last: ID3D11Texture2D,
    size: (u32, u32),
}

pub struct Compositor {
    device: ID3D11Device1,
    context: ID3D11DeviceContext,
    chain: IDXGISwapChain1,
    /// The swap chain's buffer size.
    size: (u32, u32),
    dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual,
    rect: Option<Rect>,
    frames: Option<Frames>,
    shown: bool,
}

impl Compositor {
    pub fn new(hwnd: isize, luid: u64) -> Result<Self, ViewError> {
        let (device, context) = device_on(Some(luid))?;
        let dxgi: IDXGIDevice = device.cast()?;
        let size = (1, 1);
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        // SAFETY: COM calls on live interfaces; `desc` outlives the call; the factory is the adapter's own, as a swap
        // chain needs; `hwnd` is only passed on (DirectComposition refuses a window that is not this process's).
        let (chain, dcomp, target, visual) = unsafe {
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForComposition(&device, &desc, None)?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = dcomp.CreateTargetForHwnd(HWND(hwnd as *mut _), false)?;
            let visual = dcomp.CreateVisual()?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;
            (chain, dcomp, target, visual)
        };
        Ok(Self {
            device,
            context,
            chain,
            size,
            dcomp,
            _target: target,
            visual,
            rect: None,
            frames: None,
            shown: false,
        })
    }

    pub fn place(&mut self, rect: Rect) -> Result<(), ViewError> {
        self.rect = Some(rect);
        self.transform()?;
        // SAFETY: a COM call on a live interface.
        unsafe { self.dcomp.Commit()? };
        Ok(())
    }

    pub fn open_frames(
        &mut self,
        child: isize,
        handles: [u64; 2],
        width: u32,
        height: u32,
    ) -> Result<(), ViewError> {
        let slot = |handle| -> Result<(ID3D11Texture2D, IDXGIKeyedMutex), ViewError> {
            let texture = self.open_shared(child, handle)?;
            let desc = desc_of(&texture);
            if (desc.Width, desc.Height, desc.Format) != (width, height, DXGI_FORMAT_R8G8B8A8_UNORM)
            {
                return Err(ViewError::Windows(format!(
                    "the view tool's frame is {}x{} in format {}, not {width}x{height} RGBA",
                    desc.Width, desc.Height, desc.Format.0
                )));
            }
            let mutex = texture.cast()?;
            Ok((texture, mutex))
        };
        let slots = [slot(handles[0])?, slot(handles[1])?];
        let desc = D3D11_TEXTURE2D_DESC {
            BindFlags: 0,
            MiscFlags: 0,
            ..desc_of(&slots[0].0)
        };
        let last = texture(&self.device, &desc)?;
        self.frames = Some(Frames {
            slots,
            last,
            size: (width, height),
        });
        Ok(())
    }

    pub fn show(&mut self, slot: u8) -> Result<(), ViewError> {
        let frames = self.frames.as_ref().ok_or(ViewError::NotOpen)?;
        let (texture, mutex) = &frames.slots[usize::from(slot)];
        acquire(mutex, 1, SHOW_WAIT_MS)?;
        // SAFETY: COM calls on live interfaces; the copy is ordered by the keyed mutex held between them.
        unsafe {
            self.context.CopyResource(&frames.last, texture);
            mutex.ReleaseSync(0)?;
        }
        if self.size != frames.size {
            let (width, height) = frames.size;
            // SAFETY: a COM call; no buffer of the chain is held (each is taken below for one copy only).
            unsafe {
                self.chain.ResizeBuffers(
                    0,
                    width,
                    height,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?
            };
            self.size = frames.size;
            self.transform()?;
        }
        // SAFETY: COM calls on live interfaces; `last` and the back buffer have the same size and format.
        unsafe {
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            self.context.CopyResource(&back, &frames.last);
            // Sync interval 0: the desktop compositor shows the newest frame at its next refresh, so a still scene
            // ends on its last frame and nothing here waits for the screen, in a hidden window too.
            self.chain.Present(0, DXGI_PRESENT(0)).ok()?;
        }
        if !self.shown {
            // SAFETY: a COM call; the visual keeps its own reference to the chain.
            unsafe { self.visual.SetContent(&self.chain)? };
            self.shown = true;
        }
        // SAFETY: a COM call on a live interface.
        unsafe { self.dcomp.Commit()? };
        Ok(())
    }

    pub fn skip(&mut self, slot: u8) -> Result<(), ViewError> {
        let frames = self.frames.as_ref().ok_or(ViewError::NotOpen)?;
        let (_, mutex) = &frames.slots[usize::from(slot)];
        acquire(mutex, 1, SHOW_WAIT_MS)?;
        // SAFETY: a COM call on a live interface, giving back the key taken just above.
        unsafe { mutex.ReleaseSync(0)? };
        Ok(())
    }

    /// The visual's transform: the chain's buffers stretched onto the last `place`d box.
    fn transform(&self) -> Result<(), ViewError> {
        let Some(rect) = self.rect else {
            return Ok(());
        };
        let matrix = [
            rect.width as f32 / self.size.0 as f32,
            0.0,
            0.0,
            rect.height as f32 / self.size.1 as f32,
            rect.x as f32,
            rect.y as f32,
        ];
        // SAFETY: `matrix` is six f32 in the order and layout of D2D's Matrix3x2 (M11, M12, M21, M22, M31, M32), which
        // the call reads before it returns.
        unsafe { self.visual.SetTransform2(matrix.as_ptr().cast())? };
        Ok(())
    }

    /// The texture the tool's NT handle `handle` (a value in the process `child`) names, opened on this device.
    fn open_shared(&self, child: isize, handle: u64) -> Result<ID3D11Texture2D, ViewError> {
        let mut ours = HANDLE::default();
        // SAFETY: DuplicateHandle checks both handles and writes only `ours`; a wrong value is an error, never memory
        // harm (the texture is then refused by OpenSharedResource1 or by the size check).
        unsafe {
            DuplicateHandle(
                HANDLE(child as *mut _),
                HANDLE(handle as usize as *mut _),
                GetCurrentProcess(),
                &mut ours,
                0,
                false,
                DUPLICATE_SAME_ACCESS,
            )?
        };
        // SAFETY: `ours` is this process's handle, made above; the texture keeps its own reference, so it is closed
        // once here whatever the open gave.
        let (opened, closed) = unsafe {
            let opened = self.device.OpenSharedResource1::<ID3D11Texture2D>(ours);
            (opened, CloseHandle(ours))
        };
        let texture = opened?;
        closed?;
        Ok(texture)
    }

    #[cfg(feature = "test-support")]
    pub fn read_back(&self) -> Vec<u8> {
        self.frames
            .as_ref()
            .and_then(|frames| read_rgba(&self.device, &self.context, &frames.last).ok())
            .unwrap_or_default()
    }
}

/// A device on the graphics card `luid` names, or (None) on WARP as the tool's `--warp` makes it.
fn device_on(luid: Option<u64>) -> Result<(ID3D11Device1, ID3D11DeviceContext), ViewError> {
    let adapter = luid.map(adapter_of).transpose()?;
    let driver = if adapter.is_some() {
        D3D_DRIVER_TYPE_UNKNOWN
    } else {
        D3D_DRIVER_TYPE_WARP
    };
    let (mut device, mut context) = (None, None);
    // SAFETY: the out pointers are locals that outlive the call; the levels slice is passed with its length.
    unsafe {
        D3D11CreateDevice(
            adapter.as_ref(),
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?
    };
    match (device, context) {
        (Some(device), Some(context)) => Ok((device.cast::<ID3D11Device1>()?, context)),
        _ => Err(ViewError::Windows("Direct3D 11 made no device".into())),
    }
}

fn adapter_of(luid: u64) -> Result<IDXGIAdapter, ViewError> {
    // SAFETY: COM calls on live interfaces; EnumAdapters1 ends with DXGI_ERROR_NOT_FOUND.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for index in 0.. {
            let adapter = match factory.EnumAdapters1(index) {
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                found => found?,
            };
            if luid_value(adapter.GetDesc1()?.AdapterLuid) == luid {
                return Ok(adapter.cast()?);
            }
        }
    }
    Err(ViewError::Windows(format!(
        "no graphics card has the LUID {luid:#018x}"
    )))
}

/// A LUID as one number: the high part in the top 32 bits.
fn luid_value(luid: LUID) -> u64 {
    (u64::from(luid.HighPart as u32) << 32) | u64::from(luid.LowPart)
}

fn desc_of(texture: &ID3D11Texture2D) -> D3D11_TEXTURE2D_DESC {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: GetDesc writes one D3D11_TEXTURE2D_DESC into a local.
    unsafe { texture.GetDesc(&mut desc) };
    desc
}

fn texture(
    device: &ID3D11Device,
    desc: &D3D11_TEXTURE2D_DESC,
) -> Result<ID3D11Texture2D, ViewError> {
    let mut made = None;
    // SAFETY: `desc` and the out pointer outlive the call; no initial data.
    unsafe { device.CreateTexture2D(desc, None, Some(&mut made))? };
    made.ok_or_else(|| ViewError::Windows("Direct3D 11 made no texture".into()))
}

/// Takes `mutex` with `key`, waiting at most `ms`: `Busy` when its holder has not released it with that key in time.
fn acquire(mutex: &IDXGIKeyedMutex, key: u64, ms: u32) -> Result<(), ViewError> {
    // SAFETY: the interface's own AcquireSync through its vtable and pointer, for the raw result: the wrapper reads
    // WAIT_TIMEOUT (a success code) as Ok.
    let result = unsafe { (mutex.vtable().AcquireSync)(mutex.as_raw(), key, ms) };
    match result.0 as u32 {
        code if code == WAIT_TIMEOUT.0 => Err(ViewError::Busy),
        code if code == WAIT_ABANDONED.0 => Err(ViewError::Windows(
            "the view tool stopped in the middle of a frame: its frames must be opened again"
                .into(),
        )),
        _ => Ok(result.ok()?),
    }
}

#[cfg(feature = "test-support")]
pub use test_support::{Producer, TestWindow};

#[cfg(feature = "test-support")]
use test_support::read_rgba;

#[cfg(feature = "test-support")]
mod test_support {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
        D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX,
        D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
        D3D11_USAGE_STAGING, ID3D11Device, ID3D11DeviceContext, ID3D11RenderTargetView,
        ID3D11Texture2D,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::{
        DXGI_SHARED_RESOURCE_READ, DXGI_SHARED_RESOURCE_WRITE, IDXGIKeyedMutex, IDXGIResource1,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::{Interface, PCWSTR, w};

    use super::{acquire, desc_of, device_on, texture};
    use crate::ViewError;

    /// How long the test producer waits for a key.
    const PRODUCER_WAIT_MS: u32 = 5_000;

    struct Slot {
        mutex: IDXGIKeyedMutex,
        view: ID3D11RenderTargetView,
        handle: HANDLE,
    }

    /// The view tool's side, for the tests: two shared slots on WARP (`D3D_DRIVER_TYPE_WARP`, as `--warp` makes them).
    pub struct Producer {
        context: ID3D11DeviceContext,
        slots: [Slot; 2],
    }

    impl Producer {
        pub fn new(width: u32, height: u32) -> Result<Self, ViewError> {
            let (device, context) = device_on(None)?;
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: (D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0
                    | D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX.0) as u32,
            };
            let slot = || -> Result<Slot, ViewError> {
                let shared = texture(&device, &desc)?;
                let mutex: IDXGIKeyedMutex = shared.cast()?;
                let resource: IDXGIResource1 = shared.cast()?;
                let mut view = None;
                // SAFETY: COM calls on live interfaces; the out pointer is a local; the handle is unnamed and closed
                // when its slot is dropped.
                let handle = unsafe {
                    device.CreateRenderTargetView(&shared, None, Some(&mut view))?;
                    resource.CreateSharedHandle(
                        None,
                        DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0,
                        PCWSTR::null(),
                    )?
                };
                let view =
                    view.ok_or_else(|| ViewError::Windows("Direct3D 11 made no view".into()))?;
                Ok(Slot {
                    mutex,
                    view,
                    handle,
                })
            };
            Ok(Self {
                context,
                slots: [slot()?, slot()?],
            })
        }

        /// The slots' NT handle values in this process.
        pub fn handles(&self) -> [u64; 2] {
            self.slots.each_ref().map(|slot| slot.handle.0 as u64)
        }

        /// Draws `rgba` into `slot` as the tool does: key 0, draw, release with key 1.
        pub fn draw(&mut self, slot: u8, rgba: [u8; 4]) -> Result<(), ViewError> {
            let slot = self
                .slots
                .get(usize::from(slot))
                .ok_or(ViewError::BadSlot)?;
            acquire(&slot.mutex, 0, PRODUCER_WAIT_MS)?;
            let colour = rgba.map(|c| f32::from(c) / 255.0);
            // SAFETY: COM calls on live interfaces, between the keyed mutex's acquire and release.
            unsafe {
                self.context.ClearRenderTargetView(&slot.view, &colour);
                slot.mutex.ReleaseSync(1)?;
            }
            Ok(())
        }

        /// Takes `slot` with key 1 and keeps it, as a tool that hangs holding a frame.
        pub fn hold(&mut self, slot: u8) -> Result<(), ViewError> {
            let slot = self
                .slots
                .get(usize::from(slot))
                .ok_or(ViewError::BadSlot)?;
            acquire(&slot.mutex, 1, PRODUCER_WAIT_MS)
        }
    }

    impl Drop for Slot {
        fn drop(&mut self) {
            // SAFETY: the handle CreateSharedHandle made for this slot, closed once.
            let _ = unsafe { CloseHandle(self.handle) };
        }
    }

    /// A hidden window of this process (the system's STATIC class), destroyed when dropped. Not `Send`: it is
    /// destroyed on the thread that made it.
    pub struct TestWindow(HWND);

    impl TestWindow {
        pub fn new() -> Result<Self, ViewError> {
            // SAFETY: a system class and constant strings; no parent, menu, instance or creation data.
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("studio-view test"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    640,
                    480,
                    None,
                    None,
                    None,
                    None,
                )?
            };
            Ok(Self(hwnd))
        }

        pub fn hwnd(&self) -> isize {
            self.0.0 as isize
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: the window this value made, on this thread, destroyed once.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    /// `source`'s pixels, RGBA rows top to bottom, through a staging copy.
    pub(super) fn read_rgba(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        source: &ID3D11Texture2D,
    ) -> Result<Vec<u8>, ViewError> {
        let desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            ..desc_of(source)
        };
        let staging = texture(device, &desc)?;
        let row = desc.Width as usize * 4;
        let mut pixels = Vec::with_capacity(row * desc.Height as usize);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: COM calls on live interfaces. While mapped, `pData` holds `Height` rows `RowPitch` bytes apart, each
        // at least `row` bytes (four per R8G8B8A8 pixel); it is read only before Unmap.
        unsafe {
            context.CopyResource(&staging, source);
            context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for y in 0..desc.Height as usize {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start, row));
            }
            context.Unmap(&staging, 0);
        }
        Ok(pixels)
    }
}

#[cfg(feature = "test-support")]
pub fn warp_luid() -> Result<u64, ViewError> {
    let (device, _) = device_on(None)?;
    // SAFETY: COM calls on live interfaces.
    let desc = unsafe { device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()? };
    Ok(luid_value(desc.AdapterLuid))
}
