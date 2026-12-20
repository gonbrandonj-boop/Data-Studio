//! Every Windows call of the view: Direct3D 11 and DXGI. The only file of the crate allowed `unsafe`; each block says
//! why it holds. The picture is drawn into a texture of this device, then copied into a free shared slot under its
//! keyed mutex: key 0 taken (never waited on), copied, key 1 given to the studio.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::mem::size_of_val;
use std::path::Path;
use std::time::Instant;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, WAIT_ABANDONED, WAIT_TIMEOUT};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
    D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R32G32B32_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, DXGI_SHARED_RESOURCE_READ,
    DXGI_SHARED_RESOURCE_WRITE, IDXGIAdapter1, IDXGIFactory6, IDXGIKeyedMutex, IDXGIResource1,
};
use windows::core::{Interface, PCSTR, PCWSTR, s};

use crate::counters::{Counters, micros_since};
use crate::cull::{Band, Frustum, Run, Spans, bands, bands_seen};
use crate::effects::{MOST_PICTURES, Picture};
use crate::scene::{Model, Scene, Texture};
use crate::view::{Light, V3, view_projection};

/// Why a Direct3D call failed, in Windows' words.
#[derive(Debug)]
pub struct Fail(pub String);

impl From<windows::core::Error> for Fail {
    fn from(e: windows::core::Error) -> Self {
        Fail(e.to_string())
    }
}

type R<T> = Result<T, Fail>;

const SHADERS: &str = include_str!("world.hlsl");

/// What one frame shows.
pub struct Frame {
    pub eye: V3,
    pub target: V3,
    pub light: Light,
    /// The effects' pictures now.
    pub pictures: Vec<Picture>,
}

/// Effect pictures drawn in one call: blend, texture, mirrored, first corner, corners.
type Batch = ([u8; 2], Option<usize>, bool, u32, u32);
/// An effect picture's corner: position, uv and colour bytes (RGBA).
type Corner = [f32; 6];
/// The corners of the pictures a frame draws at most (a picture is two triangles; a mesh's take more).
use crate::effects::MOST_CORNERS;
/// D3D11 blend factors 1 to 11 (ZERO to SRC_ALPHA_SAT), as the game's blend table names them.
const FACTORS: usize = 11;

struct Pipeline {
    terrain_vs: ID3D11VertexShader,
    model_vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    terrain_layout: ID3D11InputLayout,
    model_layout: ID3D11InputLayout,
    frame_cb: ID3D11Buffer,
    draw_cb: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    raster: ID3D11RasterizerState,
    depth: ID3D11DepthStencilState,
    effect_vs: ID3D11VertexShader,
    effect_ps: ID3D11PixelShader,
    effect_layout: ID3D11InputLayout,
    /// The effects: depth tested but not written, a mirroring sampler, and a state for each blend pair.
    depth_read: ID3D11DepthStencilState,
    mirror: ID3D11SamplerState,
    blends: Vec<Option<ID3D11BlendState>>,
    corners: ID3D11Buffer,
    white: ID3D11ShaderResourceView,
}

struct Slot {
    texture: ID3D11Texture2D,
    mutex: IDXGIKeyedMutex,
    handle: HANDLE,
}

impl Drop for Slot {
    fn drop(&mut self) {
        // SAFETY: the handle CreateSharedHandle made for this slot, closed once.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

struct Target {
    size: (u32, u32),
    color: ID3D11Texture2D,
    color_view: ID3D11RenderTargetView,
    depth_view: ID3D11DepthStencilView,
    slots: [Slot; 2],
}

/// Grass is gone this far from the eye (it thins out over the last half).
// shortcut: the game's own grass distance was not found in public files; tune when it is.
const GRASS_GONE: f32 = 160.0;

struct GpuMesh {
    vertices: ID3D11Buffer,
    indices: ID3D11Buffer,
    count: u32,
    texture: Option<usize>,
}

struct GpuModel {
    instances: ID3D11Buffer,
    count: u32,
    grass: bool,
    meshes: Vec<GpuMesh>,
    /// Its placements in boxes, in the order of `instances`: the stretches of them a view can see.
    spans: Spans,
}

/// The ground of one material: its indices follow one another in the index buffer.
struct GpuPart {
    texture: Option<usize>,
    tile: f32,
    first: u32,
    count: u32,
    /// The same indices in strips `STRIP` deep, each with the box around its ground.
    bands: Vec<Band>,
}

struct GpuTerrain {
    vertices: ID3D11Buffer,
    indices: ID3D11Buffer,
    parts: Vec<GpuPart>,
}

/// The ground's strips are this deep (along z): a view draws those it can see.
const STRIP: f32 = 32.0;

/// What a scene holds on the graphics card.
#[derive(Default, Clone, Copy)]
struct Held {
    instances: u32,
    textures: u32,
    texture_bytes: u64,
    mesh_bytes: u64,
}

struct GpuScene {
    textures: Vec<ID3D11ShaderResourceView>,
    terrain: Option<GpuTerrain>,
    models: Vec<GpuModel>,
    fog: [f32; 2],
    side: f32,
    held: Held,
}

/// The lists a frame's drawing fills, kept from frame to frame so drawing asks for no memory; and what the last
/// frame drew.
#[derive(Default)]
struct Work {
    runs: Vec<Run>,
    order: Vec<u32>,
    corners: Vec<Corner>,
    batches: Vec<Batch>,
    calls: u32,
    instances: u32,
    triangles: u64,
    frame_us: u32,
}

/// What a frame can see: the view's planes (`None`: everything is drawn) and where the grass's distance is
/// measured from.
struct Seeing {
    frustum: Option<Frustum>,
    from: V3,
}

/// How many frames' times can be on their way from the graphics card at once.
const CLOCKS: usize = 4;

/// One frame's time on the graphics card's own clock: a timestamp at its start and one at its end, and whether the
/// clock skipped between them.
struct Clock {
    skipped: ID3D11Query,
    from: ID3D11Query,
    to: ID3D11Query,
    /// The frame it times, while the answer is on its way.
    waiting: Option<u64>,
}

/// The graphics card's time of the frames drawn, read a frame or more after each: asked for and never waited for.
struct Timing {
    clocks: Vec<Clock>,
    /// The frames drawn so far, and the newest whose answer came with its microseconds (`None`: the clock skipped,
    /// or gave no answer).
    frames: u64,
    read: Option<(u64, Option<u32>)>,
}

/// What the graphics card says of a query.
#[derive(PartialEq, Eq, Clone, Copy)]
enum Answer {
    Here,
    Later,
    Never,
}

impl Timing {
    /// The clocks of `device`; none when it makes no timestamp queries, and then no frame is timed.
    fn new(device: &ID3D11Device) -> Self {
        let query = |kind: D3D11_QUERY| -> Option<ID3D11Query> {
            let desc = D3D11_QUERY_DESC {
                Query: kind,
                MiscFlags: 0,
            };
            let mut out = None;
            // SAFETY: `desc` and the out pointer outlive the call.
            unsafe { device.CreateQuery(&desc, Some(&mut out)) }.ok()?;
            out
        };
        let clocks = (0..CLOCKS)
            .filter_map(|_| {
                Some(Clock {
                    skipped: query(D3D11_QUERY_TIMESTAMP_DISJOINT)?,
                    from: query(D3D11_QUERY_TIMESTAMP)?,
                    to: query(D3D11_QUERY_TIMESTAMP)?,
                    waiting: None,
                })
            })
            .collect();
        Self {
            clocks,
            frames: 0,
            read: None,
        }
    }

    /// Starts a frame: the clock that times it, when one is free.
    fn begin(&mut self, c: &ID3D11DeviceContext) -> Option<usize> {
        self.read(c);
        self.frames += 1;
        let at = self.clocks.iter().position(|k| k.waiting.is_none())?;
        let clock = &self.clocks[at];
        // SAFETY: COM calls on live interfaces of this device.
        unsafe {
            c.Begin(&clock.skipped);
            c.End(&clock.from);
        }
        Some(at)
    }

    /// Ends the frame the clock `at` times.
    fn end(&mut self, c: &ID3D11DeviceContext, at: Option<usize>) {
        let Some(clock) = at.and_then(|at| self.clocks.get_mut(at)) else {
            return;
        };
        // SAFETY: COM calls on live interfaces of this device.
        unsafe {
            c.End(&clock.to);
            c.End(&clock.skipped);
        }
        clock.waiting = Some(self.frames);
    }

    /// Takes the answers that have come: each clock is asked once, and one that has no answer yet is asked again
    /// another time.
    fn read(&mut self, c: &ID3D11DeviceContext) {
        for clock in &mut self.clocks {
            let Some(frame) = clock.waiting else {
                continue;
            };
            let (mut from, mut to) = (0u64, 0u64);
            let mut skipped = D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default();
            let answers = [
                answer(c, &clock.skipped, &mut skipped),
                answer(c, &clock.to, &mut to),
                answer(c, &clock.from, &mut from),
            ];
            if answers.contains(&Answer::Later) {
                continue;
            }
            clock.waiting = None;
            let sound = answers == [Answer::Here; 3]
                && !skipped.Disjoint.as_bool()
                && skipped.Frequency > 0
                && to >= from;
            let time = sound.then(|| {
                let micros = u128::from(to - from) * 1_000_000 / u128::from(skipped.Frequency);
                u32::try_from(micros).unwrap_or(u32::MAX)
            });
            if self.read.is_none_or(|(newest, _)| frame > newest) {
                self.read = Some((frame, time));
            }
        }
    }

    /// The microseconds of the newest frame whose answer came, and whether a newer frame's is still on its way.
    fn newest(&self) -> (Option<u32>, bool) {
        let newest = self.read.map(|(frame, _)| frame);
        let waiting = (self.clocks.iter()).any(|k| k.waiting.is_some_and(|f| Some(f) > newest));
        (self.read.and_then(|(_, time)| time), waiting)
    }
}

/// Asks for a query's answer without waiting for it.
fn answer<T: Copy>(c: &ID3D11DeviceContext, query: &ID3D11Query, out: &mut T) -> Answer {
    // SAFETY: the context's own GetData through its vtable and pointer, for the raw result: the wrapper reads S_FALSE
    // ("not yet", a success code) as Ok. `out` is a plain struct of the size given, written before the call returns;
    // the flag keeps the call from flushing, so it returns at once.
    let result = unsafe {
        (c.vtable().GetData)(
            c.as_raw(),
            query.as_raw(),
            std::ptr::from_mut(out).cast(),
            size_of::<T>() as u32,
            D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32,
        )
    };
    match result.0 {
        0 => Answer::Here,
        1 => Answer::Later,
        _ => Answer::Never,
    }
}

/// The bytes of a texture `width` x `height` with every mip level, four a pixel.
fn with_mips(width: u32, height: u32) -> u64 {
    let (mut w, mut h) = (u64::from(width.max(1)), u64::from(height.max(1)));
    let mut bytes = w * h * 4;
    while w > 1 || h > 1 {
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
        bytes += w * h * 4;
    }
    bytes
}

/// The placements `models` draw, and the bytes of their vertex, index and placement buffers.
fn held(models: &[Model]) -> (u32, u64) {
    let drawn = models.iter().filter(|m| !m.instances.is_empty());
    drawn.fold((0, 0), |(instances, bytes), model| {
        let meshes: usize = (model.meshes.iter())
            .map(|m| size_of_val(&m.vertices[..]) + size_of_val(&m.indices[..]))
            .sum();
        (
            instances + model.instances.len() as u32,
            bytes + (meshes + size_of_val(&model.instances[..])) as u64,
        )
    })
}

pub struct Renderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    luid: u64,
    adapter: String,
    pipe: Pipeline,
    target: Option<Target>,
    scene: Option<GpuScene>,
    /// The monsters and NPCs, with their own textures.
    actors: Option<GpuScene>,
    /// The slot tried first for the next frame.
    next: usize,
    drawn: bool,
    /// Whether what a view cannot see is left out of its frame. On, but with `STUDIO_WORLD_VIEW_CULL=0` in the
    /// environment the view starts in: then every frame draws everything, to compare the two.
    cull: bool,
    work: RefCell<Work>,
    timing: Timing,
}

impl Renderer {
    /// A device on the high-performance graphics card, or on WARP.
    pub fn new(warp: bool) -> R<Self> {
        // SAFETY: COM calls on live interfaces; the out pointers are locals that outlive the call.
        let (adapter, device, context) = unsafe {
            let factory: IDXGIFactory6 = CreateDXGIFactory1()?;
            let adapter: IDXGIAdapter1 = match warp {
                true => factory.EnumWarpAdapter()?,
                false => {
                    factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?
                }
            };
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            (adapter, device, context)
        };
        let (Some(device), Some(context)) = (device, context) else {
            return Err(Fail("Direct3D 11 made no device".into()));
        };
        // SAFETY: GetDesc1 fills a struct it returns.
        let desc = unsafe { adapter.GetDesc1()? };
        let luid = (u64::from(desc.AdapterLuid.HighPart as u32) << 32)
            | u64::from(desc.AdapterLuid.LowPart);
        let name = desc
            .Description
            .iter()
            .take_while(|&&c| c != 0)
            .copied()
            .collect::<Vec<u16>>();
        let pipe = pipeline(&device)?;
        let timing = Timing::new(&device);
        Ok(Self {
            device,
            context,
            luid,
            adapter: String::from_utf16_lossy(&name),
            pipe,
            target: None,
            scene: None,
            next: 0,
            drawn: false,
            actors: None,
            cull: std::env::var_os("STUDIO_WORLD_VIEW_CULL").is_none_or(|v| v != "0"),
            work: RefCell::default(),
            timing,
        })
    }

    /// Whether what a view cannot see is left out of its frames.
    #[cfg(test)]
    pub fn set_culling(&mut self, on: bool) {
        self.cull = on;
    }

    /// What the last frame drew and what the graphics card holds (`seq` and `pick_us` are the session's to fill),
    /// and whether the graphics card's time of the last frame is still on its way.
    pub fn counters(&mut self) -> (Counters, bool) {
        self.timing.read(&self.context);
        let (gpu_us, waiting) = self.timing.newest();
        let work = self.work.borrow();
        let held =
            [&self.scene, &self.actors].map(|s| s.as_ref().map_or(Held::default(), |s| s.held));
        let counters = Counters {
            seq: 0,
            frame_us: work.frame_us,
            gpu_us,
            draw_calls: work.calls,
            instances_drawn: work.instances,
            instances: held[0].instances + held[1].instances,
            triangles_drawn: work.triangles,
            textures: held[0].textures + held[1].textures,
            texture_bytes: held[0].texture_bytes + held[1].texture_bytes,
            mesh_bytes: held[0].mesh_bytes + held[1].mesh_bytes,
            pick_us: None,
        };
        (counters, waiting)
    }

    pub fn luid(&self) -> u64 {
        self.luid
    }

    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// New slots and targets of `width` x `height`: the slots' NT handle values in this process.
    pub fn resize(&mut self, width: u32, height: u32) -> R<[u64; 2]> {
        self.target = None;
        self.drawn = false;
        let desc = |format: DXGI_FORMAT, bind: D3D11_BIND_FLAG, misc: u32| D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: misc,
        };
        let shared = (D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0
            | D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX.0) as u32;
        let both = D3D11_BIND_FLAG(D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0);
        let slot = || -> R<Slot> {
            let texture = texture(
                &self.device,
                &desc(DXGI_FORMAT_R8G8B8A8_UNORM, both, shared),
                None,
            )?;
            let resource: IDXGIResource1 = texture.cast()?;
            // SAFETY: a COM call on a live interface; the handle is unnamed and closed when the slot is dropped.
            let handle = unsafe {
                resource.CreateSharedHandle(
                    None,
                    DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0,
                    PCWSTR::null(),
                )?
            };
            Ok(Slot {
                mutex: texture.cast()?,
                texture,
                handle,
            })
        };
        let slots = [slot()?, slot()?];
        let color = texture(
            &self.device,
            &desc(DXGI_FORMAT_R8G8B8A8_UNORM, both, 0),
            None,
        )?;
        let depth = texture(
            &self.device,
            &desc(DXGI_FORMAT_D32_FLOAT, D3D11_BIND_DEPTH_STENCIL, 0),
            None,
        )?;
        let (mut color_view, mut depth_view) = (None, None);
        // SAFETY: COM calls on live interfaces; the out pointers are locals.
        unsafe {
            self.device
                .CreateRenderTargetView(&color, None, Some(&mut color_view))?;
            self.device
                .CreateDepthStencilView(&depth, None, Some(&mut depth_view))?;
        }
        let handles = slots.each_ref().map(|s| s.handle.0 as usize as u64);
        self.target = Some(Target {
            size: (width, height),
            color,
            color_view: made(color_view)?,
            depth_view: made(depth_view)?,
            slots,
        });
        self.next = 0;
        Ok(handles)
    }

    /// Uploads `scene`, in place of the one drawn.
    pub fn load(&mut self, scene: &Scene) -> R<()> {
        let mut textures = Vec::with_capacity(scene.textures.len());
        for t in &scene.textures {
            textures.push(self.upload_texture(t.width, t.height, &t.rgba)?);
        }
        let (instances, mut mesh_bytes) = held(&scene.models);
        let terrain = match &scene.terrain {
            Some(t) => {
                let mut indices = Vec::new();
                let mut parts = Vec::new();
                for part in &t.parts {
                    let first = indices.len() as u32;
                    parts.push(GpuPart {
                        texture: part.texture,
                        tile: part.tile,
                        first,
                        count: part.indices.len() as u32,
                        bands: bands(&t.vertices, &part.indices, first, STRIP),
                    });
                    indices.extend_from_slice(&part.indices);
                }
                mesh_bytes += (size_of_val(&t.vertices[..]) + size_of_val(&indices[..])) as u64;
                Some(GpuTerrain {
                    vertices: buffer(&self.device, &t.vertices, D3D11_BIND_VERTEX_BUFFER)?,
                    indices: buffer(&self.device, &indices, D3D11_BIND_INDEX_BUFFER)?,
                    parts,
                })
            }
            None => None,
        };
        let models = self.upload_models(&scene.models)?;
        self.scene = Some(GpuScene {
            held: Held {
                instances,
                textures: textures.len() as u32,
                texture_bytes: (scene.textures.iter())
                    .map(|t| with_mips(t.width, t.height))
                    .sum(),
                mesh_bytes,
            },
            textures,
            terrain,
            models,
            fog: scene.fog,
            side: scene.side as f32,
        });
        Ok(())
    }

    /// Uploads the monsters and NPCs (`models` with `textures`), in place of those drawn.
    pub fn load_actors(&mut self, models: &[Model], textures: &[Texture]) -> R<()> {
        let mut views = Vec::with_capacity(textures.len());
        for t in textures {
            views.push(self.upload_texture(t.width, t.height, &t.rgba)?);
        }
        let (instances, mesh_bytes) = held(models);
        let models = self.upload_models(models)?;
        self.actors = Some(GpuScene {
            held: Held {
                instances,
                textures: views.len() as u32,
                texture_bytes: textures.iter().map(|t| with_mips(t.width, t.height)).sum(),
                mesh_bytes,
            },
            textures: views,
            terrain: None,
            models,
            fog: [0.0, 0.0],
            side: 0.0,
        });
        Ok(())
    }

    fn upload_models(&self, list: &[Model]) -> R<Vec<GpuModel>> {
        let mut models = Vec::new();
        for model in list.iter().filter(|m| !m.instances.is_empty()) {
            let mut meshes = Vec::new();
            for mesh in &model.meshes {
                meshes.push(GpuMesh {
                    vertices: buffer(&self.device, &mesh.vertices, D3D11_BIND_VERTEX_BUFFER)?,
                    indices: buffer(&self.device, &mesh.indices, D3D11_BIND_INDEX_BUFFER)?,
                    count: mesh.indices.len() as u32,
                    texture: mesh.texture,
                });
            }
            models.push(GpuModel {
                instances: buffer(&self.device, &model.instances, D3D11_BIND_VERTEX_BUFFER)?,
                count: model.instances.len() as u32,
                grass: model.grass,
                meshes,
                spans: Spans::of(&model.meshes, &model.instances),
            });
        }
        Ok(models)
    }

    /// A texture with its full mip chain, made from level 0.
    fn upload_texture(&self, width: u32, height: u32, rgba: &[u8]) -> R<ID3D11ShaderResourceView> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 0,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        let made_texture = texture(&self.device, &desc, None)?;
        let mut view = None;
        // SAFETY: `rgba` holds `height` rows of `width * 4` bytes (checked by the scene), read before the call returns.
        unsafe {
            self.context.UpdateSubresource(
                &made_texture,
                0,
                None,
                rgba.as_ptr().cast(),
                width * 4,
                0,
            );
            self.device
                .CreateShaderResourceView(&made_texture, None, Some(&mut view))?;
        }
        let view = made(view)?;
        // SAFETY: a COM call on a live view of a texture made to generate mips.
        unsafe { self.context.GenerateMips(&view) };
        Ok(view)
    }

    /// Draws `frame` and hands it to a free slot: `None` when the studio still holds both.
    pub fn draw(&mut self, frame: &Frame) -> R<Option<u8>> {
        let Some(target) = &self.target else {
            return Ok(None);
        };
        let order = [self.next, 1 - self.next];
        let mut free = None;
        for at in order {
            if acquire(&target.slots[at].mutex, 0, 0)? {
                free = Some(at);
                break;
            }
        }
        let Some(at) = free else {
            return Ok(None);
        };
        let began = Instant::now();
        let clock = self.timing.begin(&self.context);
        self.render(target, frame);
        let slot = &target.slots[at];
        // SAFETY: a COM call on live interfaces; the copy is made while the slot's keyed mutex is held.
        unsafe { self.context.CopyResource(&slot.texture, &target.color) };
        self.timing.end(&self.context, clock);
        // SAFETY: a COM call on a live interface: the mutex taken above, given to the studio.
        unsafe { slot.mutex.ReleaseSync(1)? };
        self.work.borrow_mut().frame_us = micros_since(began);
        self.next = 1 - at;
        self.drawn = true;
        Ok(Some(at as u8))
    }

    /// Draws `frame` as [`Self::draw`] does, into no slot: the picture is read with [`Self::pixels`].
    #[cfg(test)]
    pub fn draw_alone(&mut self, frame: &Frame) -> R<()> {
        let Some(target) = &self.target else {
            return Err(Fail("no size was given".into()));
        };
        let began = Instant::now();
        let clock = self.timing.begin(&self.context);
        self.render(target, frame);
        self.timing.end(&self.context, clock);
        // SAFETY: a COM call on a live interface: the frame's calls are sent on, as giving a slot away sends them.
        unsafe { self.context.Flush() };
        self.work.borrow_mut().frame_us = micros_since(began);
        self.drawn = true;
        Ok(())
    }

    fn render(&self, target: &Target, frame: &Frame) {
        let (width, height) = target.size;
        let light = &frame.light;
        let sky = [light.sky[0], light.sky[1], light.sky[2], 1.0];
        let (map_fog, side) = self
            .scene
            .as_ref()
            .map_or(([1000.0, 2000.0], 0.0), |s| (s.fog, s.side));
        let fog = crate::view::fog(light, map_fog, side);
        let far = (fog[1] * 1.25).max(2000.0);
        // Players see the fog from where they stand: the point the camera looks at.
        let from = if light.as_players {
            frame.target
        } else {
            frame.eye
        };
        let matrix = view_projection(frame.eye, frame.target, width as f32 / height as f32, far);
        let mut constants = [0.0f32; 44];
        for (i, v) in matrix.iter().flatten().enumerate() {
            constants[i] = *v;
        }
        let rows: [[f32; 4]; 7] = [
            [from[0], from[1], from[2], 1.0],
            [
                light.sun_direction[0],
                light.sun_direction[1],
                light.sun_direction[2],
                0.0,
            ],
            [light.sun[0], light.sun[1], light.sun[2], 1.0],
            [light.ambient[0], light.ambient[1], light.ambient[2], 1.0],
            sky,
            [fog[0], fog[1], 0.0, 0.0],
            [light.cover, light.grade[0], light.grade[1], 0.0],
        ];
        for (i, v) in rows.iter().flatten().enumerate() {
            constants[16 + i] = *v;
        }
        let p = &self.pipe;
        let viewport = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: width as f32,
            Height: height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let c = &self.context;
        // SAFETY: COM calls on live interfaces; every slice and constant block outlives the call reading it, and
        // `constants` is the 176 bytes of the shaders' `Frame`.
        unsafe {
            c.ClearRenderTargetView(&target.color_view, &sky);
            c.ClearDepthStencilView(&target.depth_view, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            c.OMSetRenderTargets(Some(&[Some(target.color_view.clone())]), &target.depth_view);
            c.OMSetDepthStencilState(&p.depth, 0);
            c.OMSetBlendState(None, None, u32::MAX);
            c.RSSetViewports(Some(&[viewport]));
            c.RSSetState(&p.raster);
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.UpdateSubresource(&p.frame_cb, 0, None, constants.as_ptr().cast(), 0, 0);
            let buffers = [Some(p.frame_cb.clone()), Some(p.draw_cb.clone())];
            c.VSSetConstantBuffers(0, Some(&buffers));
            c.PSSetConstantBuffers(0, Some(&buffers));
            c.PSSetShader(&p.ps, None);
            c.PSSetSamplers(0, Some(&[Some(p.sampler.clone())]));
        }
        let seeing = Seeing {
            frustum: self.cull.then(|| Frustum::of(&matrix)),
            from,
        };
        let mut work = self.work.borrow_mut();
        (work.calls, work.instances, work.triangles) = (0, 0, 0);
        for scene in [&self.scene, &self.actors].into_iter().flatten() {
            self.draw_scene(scene, &seeing, &mut work);
        }
        if let Some(scene) = &self.scene {
            self.draw_effects(scene, &frame.pictures, &mut work);
        }
    }

    /// The effects' pictures, after everything solid, in batches of one texture and blend.
    fn draw_effects(&self, scene: &GpuScene, pictures: &[Picture], work: &mut Work) {
        if pictures.is_empty() {
            return;
        }
        let Work {
            order,
            corners,
            batches,
            ..
        } = work;
        // By blend, texture and mirroring; pictures alike stay in the order they came in.
        order.clear();
        order.extend(0..pictures.len().min(MOST_PICTURES) as u32);
        order.sort_unstable_by_key(|&at| {
            let p = &pictures[at as usize];
            (p.blend, p.texture, p.mirror, at)
        });
        corners.clear();
        batches.clear();
        for p in order.iter().map(|&at| &pictures[at as usize]) {
            let n = p.corners.len() - p.corners.len() % 3;
            if corners.len() + n > MOST_CORNERS {
                break;
            }
            let colour = f32::from_bits(u32::from_le_bytes(p.rgba));
            let first = corners.len() as u32;
            for (v, uv) in &p.corners[..n] {
                corners.push([v[0], v[1], v[2], uv[0], uv[1], colour]);
            }
            match batches.last_mut() {
                Some(last) if (last.0, last.1, last.2) == (p.blend, p.texture, p.mirror) => {
                    last.4 += n as u32
                }
                _ => batches.push((p.blend, p.texture, p.mirror, first, n as u32)),
            }
        }
        let (c, pipe) = (&self.context, &self.pipe);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the buffer is dynamic and CPU-writable, MOST_CORNERS corners long; `corners` holds at most that many
        // (checked as it is filled), copied while it is mapped.
        unsafe {
            if c.Map(
                &pipe.corners,
                0,
                D3D11_MAP_WRITE_DISCARD,
                0,
                Some(&mut mapped),
            )
            .is_err()
            {
                return;
            }
            std::ptr::copy_nonoverlapping(
                corners.as_ptr(),
                mapped.pData.cast::<Corner>(),
                corners.len().min(MOST_CORNERS),
            );
            c.Unmap(&pipe.corners, 0);
            c.IASetInputLayout(&pipe.effect_layout);
            c.VSSetShader(&pipe.effect_vs, None);
            c.PSSetShader(&pipe.effect_ps, None);
            c.OMSetDepthStencilState(&pipe.depth_read, 0);
            let (stride, offset) = (size_of::<Corner>() as u32, 0u32);
            c.IASetVertexBuffers(
                0,
                1,
                Some(&Some(pipe.corners.clone())),
                Some(&stride),
                Some(&offset),
            );
        }
        for &(blend, texture, mirror, first, count) in batches.iter() {
            let at =
                (usize::from(blend[0]) * FACTORS + usize::from(blend[1])).checked_sub(FACTORS + 1);
            let Some(state) = at
                .and_then(|at| pipe.blends.get(at))
                .and_then(Option::as_ref)
            else {
                continue;
            };
            let view = texture
                .and_then(|t| scene.textures.get(t))
                .unwrap_or(&pipe.white)
                .clone();
            // SAFETY: COM calls on live interfaces; the corners drawn lie in the buffer filled above.
            unsafe {
                c.OMSetBlendState(state, None, u32::MAX);
                let sampler = if mirror { &pipe.mirror } else { &pipe.sampler };
                c.PSSetSamplers(0, Some(&[Some(sampler.clone())]));
                c.PSSetShaderResources(0, Some(&[Some(view)]));
                c.Draw(count, first);
            }
            work.calls += 1;
            work.triangles += u64::from(count / 3);
        }
        // SAFETY: COM calls on live interfaces: the solid drawing's states back.
        unsafe {
            c.OMSetBlendState(None, None, u32::MAX);
            c.OMSetDepthStencilState(&pipe.depth, 0);
        }
    }

    /// `fade_end` > 0 thins a model out by distance until it is gone there (the grass).
    fn set_draw(
        &self,
        scene: &GpuScene,
        texture: Option<usize>,
        tile: f32,
        alpha_test: bool,
        fade_end: f32,
    ) {
        let view = texture.and_then(|t| scene.textures.get(t)).cloned();
        let params = [
            tile,
            f32::from(u8::from(view.is_some())),
            f32::from(u8::from(alpha_test)),
            fade_end,
        ];
        // SAFETY: COM calls on live interfaces; `params` is the 16 bytes of the shaders' `Draw`.
        unsafe {
            self.context.UpdateSubresource(
                &self.pipe.draw_cb,
                0,
                None,
                params.as_ptr().cast(),
                0,
                0,
            );
            self.context.PSSetShaderResources(0, Some(&[view]));
        }
    }

    /// The ground and the models of `scene` that `seeing` can see. The ground is drawn in the stretches of its
    /// indices in view and a model in the stretches of its placements in view, each in the order it is always drawn
    /// in; with everything in view, and with nothing left out, that is one call each, of all of it.
    fn draw_scene(&self, scene: &GpuScene, seeing: &Seeing, work: &mut Work) {
        let (c, p) = (&self.context, &self.pipe);
        if let Some(terrain) = &scene.terrain {
            // SAFETY: COM calls on live interfaces; the stride is the terrain's 24-byte vertex.
            unsafe {
                c.IASetInputLayout(&p.terrain_layout);
                c.VSSetShader(&p.terrain_vs, None);
                let (stride, offset) = (24u32, 0u32);
                c.IASetVertexBuffers(
                    0,
                    1,
                    Some(&Some(terrain.vertices.clone())),
                    Some(&stride),
                    Some(&offset),
                );
                c.IASetIndexBuffer(&terrain.indices, DXGI_FORMAT_R32_UINT, 0);
            }
            for part in &terrain.parts {
                work.runs.clear();
                match &seeing.frustum {
                    Some(frustum) => bands_seen(&part.bands, frustum, &mut work.runs),
                    None => work.runs.push((part.first, part.count)),
                }
                if work.runs.is_empty() {
                    continue;
                }
                self.set_draw(scene, part.texture, part.tile, false, 0.0);
                for &(first, count) in &work.runs {
                    // SAFETY: the indices lie in the buffer bound above: a stretch of the part's own.
                    unsafe { c.DrawIndexed(count, first, 0) };
                    work.calls += 1;
                    work.triangles += u64::from(count / 3);
                }
            }
        }
        // SAFETY: COM calls on live interfaces.
        unsafe {
            c.IASetInputLayout(&p.model_layout);
            c.VSSetShader(&p.model_vs, None);
        }
        for model in &scene.models {
            let fade_end = if model.grass { GRASS_GONE } else { 0.0 };
            work.runs.clear();
            match &seeing.frustum {
                // Grass past the distance its pixels are all dropped at is left out too.
                Some(frustum) => {
                    let gone = model.grass.then_some((seeing.from, GRASS_GONE));
                    model.spans.seen(frustum, gone, &mut work.runs);
                }
                None => work.runs.push((0, model.count)),
            }
            if work.runs.is_empty() {
                continue;
            }
            let placed: u32 = work.runs.iter().map(|run| run.1).sum();
            work.instances += placed;
            for mesh in &model.meshes {
                self.set_draw(scene, mesh.texture, 1.0, true, fade_end);
                let buffers = [Some(mesh.vertices.clone()), Some(model.instances.clone())];
                let (strides, offsets) = ([36u32, 48], [0u32, 0]);
                // SAFETY: COM calls on live interfaces; two buffers, strides and offsets each; every index is below
                // the mesh's vertex count (checked by the scene).
                unsafe {
                    c.IASetVertexBuffers(
                        0,
                        2,
                        Some(buffers.as_ptr()),
                        Some(strides.as_ptr()),
                        Some(offsets.as_ptr()),
                    );
                    c.IASetIndexBuffer(&mesh.indices, DXGI_FORMAT_R32_UINT, 0);
                }
                for &(first, count) in &work.runs {
                    // SAFETY: a COM call on a live interface; the placements `first..first + count` lie in the
                    // model's instance buffer (a stretch of its own, cull.rs), bound above.
                    unsafe { c.DrawIndexedInstanced(mesh.count, count, 0, 0, first) };
                }
                work.calls += work.runs.len() as u32;
                work.triangles += u64::from(mesh.count / 3) * u64::from(placed);
            }
        }
    }

    /// Writes the last frame drawn as a PNG at `path`.
    pub fn save(&self, path: &Path) -> R<()> {
        let (width, height, pixels) = self.pixels()?;
        image::save_buffer_with_format(
            path,
            &pixels,
            width,
            height,
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        )
        .map_err(|e| Fail(format!("{}: {e}", path.display())))
    }

    /// The last frame drawn: its width, its height and its pixels' bytes (RGBA), row after row.
    pub fn pixels(&self) -> R<(u32, u32, Vec<u8>)> {
        let (Some(target), true) = (&self.target, self.drawn) else {
            return Err(Fail("no frame has been drawn yet".into()));
        };
        let (width, height) = target.size;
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
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let staging = texture(&self.device, &desc, None)?;
        let row = width as usize * 4;
        let mut pixels = Vec::with_capacity(row * height as usize);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: COM calls on live interfaces. While mapped, `pData` holds `height` rows `RowPitch` bytes apart, each
        // at least `row` bytes (four per R8G8B8A8 pixel); it is read only before Unmap.
        unsafe {
            self.context.CopyResource(&staging, &target.color);
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for y in 0..height as usize {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start, row));
            }
            self.context.Unmap(&staging, 0);
        }
        Ok((width, height, pixels))
    }
}

fn made<T>(made: Option<T>) -> R<T> {
    made.ok_or_else(|| Fail("Direct3D 11 made nothing".into()))
}

fn texture(
    device: &ID3D11Device,
    desc: &D3D11_TEXTURE2D_DESC,
    data: Option<&D3D11_SUBRESOURCE_DATA>,
) -> R<ID3D11Texture2D> {
    let mut out = None;
    // SAFETY: `desc`, `data` and the out pointer outlive the call.
    unsafe { device.CreateTexture2D(desc, data.map(|d| d as *const _), Some(&mut out))? };
    made(out)
}

/// An immutable buffer holding `data`: plain numbers (f32 or u32 arrays). An empty slice makes a 4-byte buffer.
fn buffer<T: Copy>(device: &ID3D11Device, data: &[T], bind: D3D11_BIND_FLAG) -> R<ID3D11Buffer> {
    let zero = [0u32];
    let (pointer, bytes) = match data.is_empty() {
        true => (zero.as_ptr().cast(), 4),
        false => (data.as_ptr().cast(), size_of_val(data)),
    };
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: u32::try_from(bytes).map_err(|_| Fail("a buffer over 4 GB".into()))?,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: bind.0 as u32,
        ..Default::default()
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: pointer,
        ..Default::default()
    };
    let mut out = None;
    // SAFETY: `pointer` names `bytes` readable bytes (a slice of plain numbers), read before the call returns.
    unsafe { device.CreateBuffer(&desc, Some(&init), Some(&mut out))? };
    made(out)
}

fn constant_buffer(device: &ID3D11Device, bytes: u32) -> R<ID3D11Buffer> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: bytes,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let mut out = None;
    // SAFETY: `desc` and the out pointer outlive the call; no initial data.
    unsafe { device.CreateBuffer(&desc, None, Some(&mut out))? };
    made(out)
}

/// `entry` of the view's shaders compiled for `target`.
fn compile(entry: PCSTR, target: PCSTR) -> R<Vec<u8>> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    // SAFETY: the source is passed with its length; the names are constant strings; both out pointers are locals.
    let compiled = unsafe {
        D3DCompile(
            SHADERS.as_ptr().cast(),
            SHADERS.len(),
            s!("world.hlsl"),
            None,
            None,
            entry,
            target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    let bytes = |blob: &ID3DBlob| {
        // SAFETY: a blob's pointer names its size in bytes while the blob lives.
        unsafe {
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
                .to_vec()
        }
    };
    match (compiled, code) {
        (Ok(()), Some(code)) => Ok(bytes(&code)),
        (result, _) => Err(Fail(format!(
            "the view's shaders do not compile: {}{}",
            result.err().map(|e| e.to_string()).unwrap_or_default(),
            errors
                .map(|e| String::from_utf8_lossy(&bytes(&e)).into_owned())
                .unwrap_or_default()
        ))),
    }
}

fn element(name: PCSTR, format: DXGI_FORMAT, slot: u32, offset: u32) -> D3D11_INPUT_ELEMENT_DESC {
    let instance = slot == 1;
    D3D11_INPUT_ELEMENT_DESC {
        SemanticName: name,
        SemanticIndex: 0,
        Format: format,
        InputSlot: slot,
        AlignedByteOffset: offset,
        InputSlotClass: match instance {
            true => D3D11_INPUT_PER_INSTANCE_DATA,
            false => D3D11_INPUT_PER_VERTEX_DATA,
        },
        InstanceDataStepRate: u32::from(instance),
    }
}

fn pipeline(device: &ID3D11Device) -> R<Pipeline> {
    let terrain_code = compile(s!("terrain_vs"), s!("vs_5_0"))?;
    let model_code = compile(s!("model_vs"), s!("vs_5_0"))?;
    let ps_code = compile(s!("ps"), s!("ps_5_0"))?;
    let f3 = DXGI_FORMAT_R32G32B32_FLOAT;
    let terrain_input = [
        element(s!("POSITION"), f3, 0, 0),
        element(s!("NORMAL"), f3, 0, 12),
    ];
    let model_input = [
        element(s!("POSITION"), f3, 0, 0),
        element(s!("NORMAL"), f3, 0, 12),
        element(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, 0, 24),
        element(s!("COLOR"), DXGI_FORMAT_B8G8R8A8_UNORM, 0, 32),
        element(s!("RIGHT"), f3, 1, 0),
        element(s!("UP"), f3, 1, 12),
        element(s!("FORWARD"), f3, 1, 24),
        element(s!("PLACE"), f3, 1, 36),
    ];
    let sampler = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_ANISOTROPIC,
        AddressU: D3D11_TEXTURE_ADDRESS_WRAP,
        AddressV: D3D11_TEXTURE_ADDRESS_WRAP,
        AddressW: D3D11_TEXTURE_ADDRESS_WRAP,
        MaxAnisotropy: 8,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MaxLOD: f32::MAX,
        ..Default::default()
    };
    let raster = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: D3D11_CULL_NONE,
        DepthClipEnable: true.into(),
        ..Default::default()
    };
    let depth = D3D11_DEPTH_STENCIL_DESC {
        DepthEnable: true.into(),
        DepthWriteMask: D3D11_DEPTH_WRITE_MASK_ALL,
        DepthFunc: D3D11_COMPARISON_LESS,
        ..Default::default()
    };
    let effect_code = compile(s!("effect_vs"), s!("vs_5_0"))?;
    let effect_ps_code = compile(s!("effect_ps"), s!("ps_5_0"))?;
    let effect_input = [
        element(s!("POSITION"), f3, 0, 0),
        element(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, 0, 12),
        element(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, 0, 20),
    ];
    let mirror = D3D11_SAMPLER_DESC {
        AddressU: D3D11_TEXTURE_ADDRESS_MIRROR,
        AddressV: D3D11_TEXTURE_ADDRESS_MIRROR,
        AddressW: D3D11_TEXTURE_ADDRESS_MIRROR,
        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
        MaxAnisotropy: 1,
        ..sampler
    };
    let depth_read = D3D11_DEPTH_STENCIL_DESC {
        DepthWriteMask: D3D11_DEPTH_WRITE_MASK_ZERO,
        ..depth
    };
    let corners = D3D11_BUFFER_DESC {
        ByteWidth: (MOST_CORNERS * size_of::<Corner>()) as u32,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        ..Default::default()
    };
    let white = [255u8; 4];
    let white_desc = D3D11_TEXTURE2D_DESC {
        Width: 1,
        Height: 1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let white_data = D3D11_SUBRESOURCE_DATA {
        pSysMem: white.as_ptr().cast(),
        SysMemPitch: 4,
        SysMemSlicePitch: 0,
    };
    let white_texture = texture(device, &white_desc, Some(&white_data))?;
    let (mut effect_vs, mut effect_ps, mut effect_layout) = (None, None, None);
    let (mut mirror_state, mut depth_read_state, mut corners_buffer, mut white_view) =
        (None, None, None, None);
    let mut blends = Vec::with_capacity(FACTORS * FACTORS);
    // SAFETY: COM calls on live interfaces; every description, code slice and out pointer outlives its call.
    unsafe {
        device.CreateVertexShader(&effect_code, None, Some(&mut effect_vs))?;
        device.CreatePixelShader(&effect_ps_code, None, Some(&mut effect_ps))?;
        device.CreateInputLayout(&effect_input, &effect_code, Some(&mut effect_layout))?;
        device.CreateSamplerState(&mirror, Some(&mut mirror_state))?;
        device.CreateDepthStencilState(&depth_read, Some(&mut depth_read_state))?;
        device.CreateBuffer(&corners, None, Some(&mut corners_buffer))?;
        device.CreateShaderResourceView(&white_texture, None, Some(&mut white_view))?;
        for source in 1..=FACTORS as i32 {
            for destination in 1..=FACTORS as i32 {
                let mut desc = D3D11_BLEND_DESC::default();
                desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                    BlendEnable: true.into(),
                    SrcBlend: D3D11_BLEND(source),
                    DestBlend: D3D11_BLEND(destination),
                    BlendOp: D3D11_BLEND_OP_ADD,
                    SrcBlendAlpha: D3D11_BLEND_ZERO,
                    DestBlendAlpha: D3D11_BLEND_ONE,
                    BlendOpAlpha: D3D11_BLEND_OP_ADD,
                    // The frame stays opaque for the studio: colour only.
                    RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_RED.0 as u8
                        | D3D11_COLOR_WRITE_ENABLE_GREEN.0 as u8
                        | D3D11_COLOR_WRITE_ENABLE_BLUE.0 as u8,
                };
                let mut state = None;
                // A pair Direct3D refuses draws nothing.
                blends.push(
                    device
                        .CreateBlendState(&desc, Some(&mut state))
                        .ok()
                        .and(state),
                );
            }
        }
    }
    let (mut terrain_vs, mut model_vs, mut ps) = (None, None, None);
    let (mut terrain_layout, mut model_layout) = (None, None);
    let (mut sampler_state, mut raster_state, mut depth_state) = (None, None, None);
    // SAFETY: COM calls on live interfaces; every description, code slice and out pointer outlives its call.
    unsafe {
        device.CreateVertexShader(&terrain_code, None, Some(&mut terrain_vs))?;
        device.CreateVertexShader(&model_code, None, Some(&mut model_vs))?;
        device.CreatePixelShader(&ps_code, None, Some(&mut ps))?;
        device.CreateInputLayout(&terrain_input, &terrain_code, Some(&mut terrain_layout))?;
        device.CreateInputLayout(&model_input, &model_code, Some(&mut model_layout))?;
        device.CreateSamplerState(&sampler, Some(&mut sampler_state))?;
        device.CreateRasterizerState(&raster, Some(&mut raster_state))?;
        device.CreateDepthStencilState(&depth, Some(&mut depth_state))?;
    }
    Ok(Pipeline {
        terrain_vs: made(terrain_vs)?,
        model_vs: made(model_vs)?,
        ps: made(ps)?,
        terrain_layout: made(terrain_layout)?,
        model_layout: made(model_layout)?,
        frame_cb: constant_buffer(device, 176)?,
        draw_cb: constant_buffer(device, 16)?,
        sampler: made(sampler_state)?,
        raster: made(raster_state)?,
        depth: made(depth_state)?,
        effect_vs: made(effect_vs)?,
        effect_ps: made(effect_ps)?,
        effect_layout: made(effect_layout)?,
        depth_read: made(depth_read_state)?,
        mirror: made(mirror_state)?,
        blends,
        corners: made(corners_buffer)?,
        white: made(white_view)?,
    })
}

/// Takes `mutex` with `key`, waiting at most `ms`: `false` when its holder has not given it back with that key.
fn acquire(mutex: &IDXGIKeyedMutex, key: u64, ms: u32) -> R<bool> {
    // SAFETY: the interface's own AcquireSync through its vtable and pointer, for the raw result: the wrapper reads
    // WAIT_TIMEOUT (a success code) as Ok.
    let result = unsafe { (mutex.vtable().AcquireSync)(mutex.as_raw(), key, ms) };
    match result.0 as u32 {
        code if code == WAIT_TIMEOUT.0 => Ok(false),
        code if code == WAIT_ABANDONED.0 => Err(Fail(
            "the studio let go of a frame in the middle of a copy".into(),
        )),
        _ => result.ok().map(|()| true).map_err(Fail::from),
    }
}
