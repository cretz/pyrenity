//! Draws a frame: the room and logs into a bright (HDR) picture, the flames over it from
//! the GPU flame grid, sparks, then bloom and the final filmic picture.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

use crate::camera::Camera;
use crate::gpu;
use crate::meshgen;

pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

const COMMON: &str = include_str!("shaders/common.wgsl");

fn with_common(src: &str) -> String {
    format!("{COMMON}\n{src}")
}

/// How much the GPU is asked to do. Picked from how fast frames come, or set by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub tier: u32,
    /// Scene drawn at this share of the screen size.
    pub render_scale: f32,
    /// Flame grid cells (x, y, z).
    pub fire_dims: (u32, u32, u32),
    /// Steps along each flame ray.
    pub fire_steps: u32,
    /// Flame picture at this share of the scene size.
    pub fire_scale: f32,
    pub sparks: u32,
    pub bloom_levels: u32,
}

impl Quality {
    pub fn tier(t: u32) -> Quality {
        match t {
            0 => Quality {
                tier: 0,
                render_scale: 0.6,
                fire_dims: (32, 40, 16),
                fire_steps: 28,
                fire_scale: 0.5,
                sparks: 1024,
                bloom_levels: 4,
            },
            1 => Quality {
                tier: 1,
                render_scale: 0.75,
                fire_dims: (40, 52, 20),
                fire_steps: 40,
                fire_scale: 0.5,
                sparks: 2048,
                bloom_levels: 5,
            },
            2 => Quality {
                tier: 2,
                render_scale: 1.0,
                fire_dims: (48, 64, 24),
                fire_steps: 56,
                fire_scale: 0.5,
                sparks: 4096,
                bloom_levels: 5,
            },
            _ => Quality {
                tier: 3,
                render_scale: 1.0,
                fire_dims: (64, 84, 32),
                fire_steps: 80,
                fire_scale: 0.75,
                sparks: 8192,
                bloom_levels: 6,
            },
        }
    }
}

/// The flame grid's box in the world.
pub const FIRE_MIN: Vec3 = Vec3::new(-0.52, 0.0, -0.47);
pub const FIRE_MAX: Vec3 = Vec3::new(0.52, 1.02, 0.04);
/// The flame grid's box in the castle's great fireplace.
pub const CASTLE_FIRE_MIN: Vec3 = Vec3::new(-0.6, 0.0, -0.62);
pub const CASTLE_FIRE_MAX: Vec3 = Vec3::new(0.6, 1.15, 0.04);
/// The flame grid's box outdoors: the ring of stones, and taller.
pub const CAMP_FIRE_MIN: Vec3 = Vec3::new(-0.56, 0.0, -0.76);
pub const CAMP_FIRE_MAX: Vec3 = Vec3::new(0.56, 1.2, 0.33);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    screen: [f32; 4],
    light_pos: [[f32; 4]; 4],
    light_col: [[f32; 4]; 4],
    ambient: [f32; 4],
    misc: [f32; 4],
    /// x: where the fire is (0 fireplace, 1 campfire), y: how many occluders.
    site: [f32; 4],
    sky_top: [f32; 4],
    sky_low: [f32; 4],
    sun: [f32; 4],
    sun_col: [f32; 4],
    /// Logs that cast shadows from the firelight: pairs of (end a, radius), (end b, 0).
    occluders: [[f32; 4]; 32],
}

/// The sky outdoors at some time of day: its colors, the sun, and the light it gives.
/// Indoors it is always night outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// Overhead, and at the horizon.
    pub top: Vec3,
    pub low: Vec3,
    /// Toward the sun.
    pub sun: Vec3,
    /// Sunlight (none at night).
    pub sun_col: Vec3,
    /// Light from the whole sky.
    pub ambient: Vec3,
    /// How much day it is: 0 night, 1 full day.
    pub day: f32,
}

impl Sky {
    pub fn at(t: pyrenity_sim::site::TimeOfDay) -> Sky {
        use pyrenity_sim::site::TimeOfDay as T;
        match t {
            // The sun just up, low on the left over the sea: warm gold and pink, the sky
            // still pale blue above.
            T::Sunrise => Sky {
                top: Vec3::new(0.18, 0.26, 0.5),
                low: Vec3::new(1.0, 0.62, 0.42),
                sun: Vec3::new(-0.55, 0.1, -0.83).normalize(),
                sun_col: Vec3::new(1.1, 0.66, 0.38),
                ambient: Vec3::new(0.13, 0.12, 0.15),
                day: 0.65,
            },
            T::Day => Sky {
                top: Vec3::new(0.3, 0.5, 0.95),
                low: Vec3::new(0.8, 0.88, 1.0),
                sun: Vec3::new(0.35, 0.75, -0.55).normalize(),
                sun_col: Vec3::new(1.05, 1.0, 0.92),
                ambient: Vec3::new(0.2, 0.24, 0.32),
                day: 1.0,
            },
            // The sun going down on the right, deep orange, the sky above turning dark.
            T::Dusk => Sky {
                top: Vec3::new(0.07, 0.07, 0.2),
                low: Vec3::new(0.85, 0.38, 0.22),
                sun: Vec3::new(0.55, 0.04, -0.83).normalize(),
                sun_col: Vec3::new(1.0, 0.42, 0.2),
                ambient: Vec3::new(0.08, 0.06, 0.09),
                day: 0.4,
            },
            // Moonlight.
            T::Night => Sky {
                top: Vec3::ZERO,
                low: Vec3::ZERO,
                sun: Vec3::new(-0.5, 0.45, -0.7).normalize(),
                sun_col: Vec3::ZERO,
                ambient: Vec3::new(0.012, 0.017, 0.032),
                day: 0.0,
            },
        }
    }

    /// Moves a step `k` (0 to 1) of the way toward another, for a gentle change.
    pub fn ease(&mut self, to: &Sky, k: f32) {
        self.top = self.top.lerp(to.top, k);
        self.low = self.low.lerp(to.low, k);
        self.sun = self.sun.lerp(to.sun, k).try_normalize().unwrap_or(to.sun);
        self.sun_col = self.sun_col.lerp(to.sun_col, k);
        self.ambient = self.ambient.lerp(to.ambient, k);
        self.day += (to.day - self.day) * k;
    }
}

/// A light from the fire.
#[derive(Clone, Copy, Debug, Default)]
pub struct Light {
    pub pos: Vec3,
    pub soft: f32,
    pub color: Vec3,
}

/// One log as the renderer draws it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LogInstance {
    pub model: [[f32; 4]; 4],
    /// shape, radius, length, taper
    pub dims: [f32; 4],
    pub lumps: [f32; 4],
    /// bend, wood, tile x, tile y
    pub misc: [f32; 4],
    /// nu, nv, seed, highlight
    pub grid: [f32; 4],
}

/// Burn state texels for one log tile: (nu + 2) by (nv + 2) with a border, two textures.
pub struct LogTile {
    pub tile: u32,
    pub w: u32,
    pub h: u32,
    pub a: Vec<[u8; 4]>,
    pub b: Vec<[u8; 4]>,
}

pub const TILE: u32 = 26;
pub const ATLAS_TILES: u32 = 16;

/// Something feeding the flames: where, how big, and what it gives.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Emitter {
    pub pos: [f32; 4],
    /// flame rate, smoke rate, tint a, tint b
    pub val: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Spark {
    /// xyz, life seconds
    pub pos: [f32; 4],
    /// velocity xyz, temperature C
    pub vel: [f32; 4],
}

/// A vertex of a sheet of paper.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SheetVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// layer, picture u scale, picture v scale, kind (0 photo, 1 note)
    pub info: [f32; 4],
}

/// Vertices across and down each drawn sheet.
pub const SHEET_X: u32 = 25;
pub const SHEET_Y: u32 = 19;
/// Pictures (photos and notes) that can be in the fire at once.
pub const PICTURE_LAYERS: u32 = 8;
pub const PICTURE_SIZE: u32 = 512;
/// Room for previews of things being placed.
const GHOST_VERTS: usize = 8192;
const GHOST_INDICES: usize = 24576;
/// Room for the small things in the fire and around it: tinder, and fireflies by the
/// campfire.
const PROPS_VERTS: usize = 32768;
const PROPS_INDICES: usize = 98304;

/// Everything a frame needs to know.
pub struct FrameInput<'a> {
    pub camera: Camera,
    pub time: f32,
    pub dt: f32,
    pub lights: [Light; 4],
    pub ambient: Vec3,
    pub bounce: f32,
    pub fire_power: f32,
    pub logs: &'a [LogInstance],
    /// SHEET_X by SHEET_Y vertices per sheet, sheet after sheet.
    pub sheets: &'a [SheetVertex],
    /// See-through previews of where logs will settle.
    pub ghosts: &'a [LogInstance],
    /// See-through previews of other things being placed.
    pub ghost_mesh: Option<&'a meshgen::Mesh>,
    /// The last sheet in `sheets` is a ghost (a photo or note being placed).
    pub ghost_sheet: bool,
    /// Small things in the fire drawn as they are each frame (tinder).
    pub props: Option<&'a meshgen::Mesh>,
    /// The poker, if out: tip and direction back along the handle.
    pub tool: Option<(Vec3, Vec3)>,
    /// A marshmallow on a stick: where, toast, burning, turn.
    pub marshmallow: Option<(Vec3, f32, f32, f32)>,
    pub emitters: &'a [Emitter],
    /// Clumps of flame, drawn as tongues in the real style.
    pub tongues: &'a [Emitter],
    /// Logs as capsules (end, end, radius), for the shadows they cast.
    pub occluders: &'a [(Vec3, Vec3, f32)],
    pub draft: f32,
    pub blow: Option<(Vec3, Vec3, f32)>,
    pub exposure: f32,
    /// Flame brightness.
    pub flame: f32,
    pub bloom: f32,
    pub rise: f32,
    pub fade: f32,
    /// Flame look: 0 soft, 1 lively.
    pub style: u32,
    /// Flames nearer the eye than this fade away (more while watching something close).
    pub flame_near: f32,
    /// Where the waves are at the beach, 0 to 1.
    pub wave: f32,
    /// The sky outdoors.
    pub sky: Sky,
    /// Paper lying on the fire (middle, radius, how much of it is still whole), most whole
    /// first: the flames under it are held down. The first `MAX_COVERS` count.
    pub covers: Vec<(Vec3, f32, f32)>,
}

struct Target {
    tex: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Target {
    fn new(
        device: &wgpu::Device,
        label: &str,
        size: (u32, u32),
        format: wgpu::TextureFormat,
    ) -> Target {
        let tex = gpu::texture_2d(
            device,
            label,
            size,
            format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let view = tex.create_view(&Default::default());
        Target { tex, view }
    }
}

struct Fire {
    dims: (u32, u32, u32),
    vel: [wgpu::Texture; 2],
    sca: [wgpu::Texture; 2],
    vel_views: [wgpu::TextureView; 2],
    sca_views: [wgpu::TextureView; 2],
    emitters: wgpu::Buffer,
    emit_cap: u32,
    params: wgpu::Buffer,
    sim_groups: [wgpu::BindGroup; 2],
    splat_pipe: wgpu::ComputePipeline,
    step_pipe: wgpu::ComputePipeline,
    /// Which of the pair holds the latest state.
    cur: usize,
    draw_params: wgpu::Buffer,
    draw_layout: wgpu::BindGroupLayout,
    comp_layout: wgpu::BindGroupLayout,
    draw_pipe: wgpu::RenderPipeline,
    comp_pipe: wgpu::RenderPipeline,
    /// Fire steps not yet run, seconds.
    pending: f32,
    /// Real flames: tongues of flame drawn up from clumps of burning spots.
    tongue_pipe: wgpu::RenderPipeline,
    tongue_group: wgpu::BindGroup,
    tongue_buf: wgpu::Buffer,
}

struct Sparks {
    buf: wgpu::Buffer,
    cap: u32,
    head: u32,
    params: wgpu::Buffer,
    update_layout: wgpu::BindGroupLayout,
    update_pipe: wgpu::ComputePipeline,
    draw_pipe: wgpu::RenderPipeline,
    draw_group: wgpu::BindGroup,
}

struct Post {
    layout: wgpu::BindGroupLayout,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    final_pipe: wgpu::RenderPipeline,
    levels: Vec<Target>,
    params: Vec<wgpu::Buffer>,
    final_params: wgpu::Buffer,
    lum_pipe: wgpu::RenderPipeline,
    adapt_pipe: wgpu::RenderPipeline,
    lum_now: Target,
    adapted: [Target; 2],
    adapt_params: wgpu::Buffer,
    cur: std::cell::Cell<usize>,
}

pub struct Renderer {
    /// Frames left of the eye adjusting quickly.
    adapt_snap: u32,
    /// Where the fire is: which scene is drawn, and the flame grid's box.
    pub site: pyrenity_sim::site::Site,
    fire_min: Vec3,
    fire_max: Vec3,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// Format of the picture handed to `render` (an sRGB view).
    pub format: wgpu::TextureFormat,
    pub quality: Quality,
    size: (u32, u32),
    inner: (u32, u32),
    globals: wgpu::Buffer,
    globals_layout: wgpu::BindGroupLayout,
    globals_group: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    hdr: Target,
    depth: Target,
    fire_target: Target,
    room_pipe: wgpu::RenderPipeline,
    room_vb: wgpu::Buffer,
    room_ib: wgpu::Buffer,
    room_count: u32,
    log_pipe: wgpu::RenderPipeline,
    ghost_pipe: wgpu::RenderPipeline,
    ghost_inst: wgpu::Buffer,
    ghost_mesh_pipe: wgpu::RenderPipeline,
    ghost_sheet_pipe: wgpu::RenderPipeline,
    ghost_mesh_vb: wgpu::Buffer,
    ghost_mesh_ib: wgpu::Buffer,
    ghost_mesh_count: u32,
    props_vb: wgpu::Buffer,
    props_ib: wgpu::Buffer,
    props_count: u32,
    tool_vb: wgpu::Buffer,
    tool_ib: wgpu::Buffer,
    tool_count: u32,
    treat_vb: wgpu::Buffer,
    treat_ib: wgpu::Buffer,
    treat_count: u32,
    log_vb: wgpu::Buffer,
    log_ib: wgpu::Buffer,
    log_count: u32,
    log_inst: wgpu::Buffer,
    log_inst_cap: u32,
    burn_a: wgpu::Texture,
    burn_b: wgpu::Texture,
    log_group: wgpu::BindGroup,
    sheet_pipe: wgpu::RenderPipeline,
    sheet_vb: wgpu::Buffer,
    sheet_ib: wgpu::Buffer,
    sheet_group: wgpu::BindGroup,
    pictures: wgpu::Texture,
    sheet_burns: wgpu::Texture,
    fire: Fire,
    sparks: Sparks,
    post: Post,
    ui: UiPass,
    frame: u64,
    /// Sparks waiting to go into the buffer.
    spawn: Vec<Spark>,
}

fn depth_state(write: bool) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH,
        depth_write_enabled: Some(write),
        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

impl Renderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        quality: Quality,
    ) -> Renderer {
        let d = &device;
        let sampler = gpu::linear_sampler(d, false);
        let globals = gpu::buffer(
            d,
            "globals",
            size_of::<Globals>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let all = wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE;
        let globals_layout = gpu::layout(d, "globals", &[(0, all, gpu::uniform_entry())]);
        let globals_group = gpu::bind(
            d,
            "globals",
            &globals_layout,
            &[globals.as_entire_binding()],
        );
        let inner = Self::inner_size(size, &quality);

        // Room.
        let room = meshgen::room();
        let room_vb = gpu::buffer_init(
            d,
            "room vb",
            bytemuck::cast_slice(&room.verts),
            wgpu::BufferUsages::VERTEX,
        );
        let room_ib = gpu::buffer_init(
            d,
            "room ib",
            bytemuck::cast_slice(&room.indices),
            wgpu::BufferUsages::INDEX,
        );
        let scene_mod = gpu::shader(d, "scene", &with_common(include_str!("shaders/scene.wgsl")));
        let room_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("room"),
            bind_group_layouts: &[Some(&globals_layout)],
            immediate_size: 0,
        });
        let room_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("room"),
            layout: Some(&room_layout),
            vertex: wgpu::VertexState {
                module: &scene_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<meshgen::Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32, 4 => Float32],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &scene_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(HDR.into())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(true)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        // Previews of things being placed (a poker, a pinch of salt, a photo...): see-through
        // and softly lit, not hiding what is behind.
        let ghost_mesh_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ghost mesh"),
            layout: Some(&room_layout),
            vertex: wgpu::VertexState {
                module: &scene_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<meshgen::Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32, 4 => Float32],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &scene_mod,
                entry_point: Some("fs_ghost"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(false)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let props_vb = gpu::buffer(
            d,
            "props vb",
            (PROPS_VERTS * size_of::<meshgen::Vertex>()) as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let props_ib = gpu::buffer(
            d,
            "props ib",
            (PROPS_INDICES * 4) as u64,
            wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        );
        let ghost_mesh_vb = gpu::buffer(
            d,
            "ghost mesh vb",
            (GHOST_VERTS * size_of::<meshgen::Vertex>()) as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let ghost_mesh_ib = gpu::buffer(
            d,
            "ghost mesh ib",
            (GHOST_INDICES * 4) as u64,
            wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        );

        // Logs.
        let (log_verts, log_idx) = log_mesh();
        let log_vb = gpu::buffer_init(
            d,
            "log vb",
            bytemuck::cast_slice(&log_verts),
            wgpu::BufferUsages::VERTEX,
        );
        let log_ib = gpu::buffer_init(
            d,
            "log ib",
            bytemuck::cast_slice(&log_idx),
            wgpu::BufferUsages::INDEX,
        );
        let log_inst_cap = 256;
        let log_inst = gpu::buffer(
            d,
            "log instances",
            (log_inst_cap as usize * size_of::<LogInstance>()) as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let atlas = (TILE * ATLAS_TILES, TILE * ATLAS_TILES);
        let tex_usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let burn_a = gpu::texture_2d(
            d,
            "burn a",
            atlas,
            wgpu::TextureFormat::Rgba8Unorm,
            tex_usage,
        );
        let burn_b = gpu::texture_2d(
            d,
            "burn b",
            atlas,
            wgpu::TextureFormat::Rgba8Unorm,
            tex_usage,
        );
        let frag = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let log_layout = gpu::layout(
            d,
            "logs",
            &[
                (
                    0,
                    frag,
                    gpu::tex_entry(wgpu::TextureViewDimension::D2, true),
                ),
                (
                    1,
                    frag,
                    gpu::tex_entry(wgpu::TextureViewDimension::D2, true),
                ),
                (2, frag, gpu::sampler_entry()),
            ],
        );
        let log_group = gpu::bind(
            d,
            "logs",
            &log_layout,
            &[
                wgpu::BindingResource::TextureView(&burn_a.create_view(&Default::default())),
                wgpu::BindingResource::TextureView(&burn_b.create_view(&Default::default())),
                wgpu::BindingResource::Sampler(&sampler),
            ],
        );
        let log_mod = gpu::shader(d, "log", &with_common(include_str!("shaders/log.wgsl")));
        let log_pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("logs"),
            bind_group_layouts: &[Some(&globals_layout), Some(&log_layout)],
            immediate_size: 0,
        });
        let log_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("logs"),
            layout: Some(&log_pl),
            vertex: wgpu::VertexState {
                module: &log_mod,
                entry_point: Some("vs_main"),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 16,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<LogInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
                            5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4
                        ],
                    }),
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &log_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(HDR.into())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(true)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        // Paper.
        let pictures = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("pictures"),
            size: wgpu::Extent3d {
                width: PICTURE_SIZE,
                height: PICTURE_SIZE,
                depth_or_array_layers: PICTURE_LAYERS,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: tex_usage,
            view_formats: &[],
        });
        let sheet_burns = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("sheet burns"),
            size: wgpu::Extent3d {
                width: pyrenity_sim::sheet::BX as u32,
                height: pyrenity_sim::sheet::BY as u32,
                depth_or_array_layers: PICTURE_LAYERS,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: tex_usage,
            view_formats: &[],
        });
        let arr = wgpu::TextureViewDimension::D2Array;
        let sheet_layout = gpu::layout(
            d,
            "sheets",
            &[
                (0, frag, gpu::tex_entry(arr, true)),
                (1, frag, gpu::tex_entry(arr, true)),
                (2, frag, gpu::sampler_entry()),
            ],
        );
        let arr_view = |t: &wgpu::Texture| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(arr),
                ..Default::default()
            })
        };
        let sheet_group = gpu::bind(
            d,
            "sheets",
            &sheet_layout,
            &[
                wgpu::BindingResource::TextureView(&arr_view(&pictures)),
                wgpu::BindingResource::TextureView(&arr_view(&sheet_burns)),
                wgpu::BindingResource::Sampler(&sampler),
            ],
        );
        let sheet_mod = gpu::shader(d, "sheet", &with_common(include_str!("shaders/sheet.wgsl")));
        let sheet_pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sheets"),
            bind_group_layouts: &[Some(&globals_layout), Some(&sheet_layout)],
            immediate_size: 0,
        });
        let sheet_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sheets"),
            layout: Some(&sheet_pl),
            vertex: wgpu::VertexState {
                module: &sheet_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<SheetVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sheet_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(HDR.into())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(true)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        // A photo or note about to be laid on: the paper shader, see-through.
        let ghost_sheet_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ghost sheet"),
            layout: Some(&sheet_pl),
            vertex: wgpu::VertexState {
                module: &sheet_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<SheetVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sheet_mod,
                entry_point: Some("fs_ghost"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(false)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sheet_vb = gpu::buffer(
            d,
            "sheet vb",
            (PICTURE_LAYERS * SHEET_X * SHEET_Y) as u64 * size_of::<SheetVertex>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let mut sheet_idx = Vec::new();
        for j in 0..SHEET_Y - 1 {
            for i in 0..SHEET_X - 1 {
                let a = j * SHEET_X + i;
                let b = a + SHEET_X;
                sheet_idx.extend_from_slice(&[a, b + 1, a + 1, a, b, b + 1]);
            }
        }
        let sheet_ib = gpu::buffer_init(
            d,
            "sheet ib",
            bytemuck::cast_slice(&sheet_idx),
            wgpu::BufferUsages::INDEX,
        );

        // Ghosts: the log shader, see-through, not hiding what is behind.
        let ghost_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ghosts"),
            layout: Some(&log_pl),
            vertex: wgpu::VertexState {
                module: &log_mod,
                entry_point: Some("vs_main"),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 16,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<LogInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
                            5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4
                        ],
                    }),
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &log_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(false)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let ghost_inst = gpu::buffer(
            d,
            "ghost instances",
            8 * size_of::<LogInstance>() as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        // The poker: a unit rod along +y from the tip, scaled and placed each frame.
        let (tool_vb, tool_ib, tool_count) = {
            let mut m = meshgen::Mesh::default();
            m.rod(
                Vec3::ZERO,
                Vec3::new(0.0, 1.0, 0.0),
                0.009,
                8,
                meshgen::mat::IRON,
            );
            let n = m.verts.len();
            (
                gpu::buffer(
                    d,
                    "tool vb",
                    (n * 4 * size_of::<meshgen::Vertex>()) as u64,
                    wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                ),
                gpu::buffer_init(
                    d,
                    "tool ib",
                    bytemuck::cast_slice(&m.indices),
                    wgpu::BufferUsages::INDEX,
                ),
                m.indices.len() as u32,
            )
        };

        let (treat_vb, treat_ib, treat_count) = {
            let m = meshgen::marshmallow(Vec3::ZERO, 0.0, 0.0, 0.0);
            (
                gpu::buffer(
                    d,
                    "treat vb",
                    (m.verts.len() * size_of::<meshgen::Vertex>()) as u64,
                    wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                ),
                gpu::buffer_init(
                    d,
                    "treat ib",
                    bytemuck::cast_slice(&m.indices),
                    wgpu::BufferUsages::INDEX,
                ),
                m.indices.len() as u32,
            )
        };

        let hdr = Target::new(d, "hdr", inner, HDR);
        let depth = Target::new(d, "depth", inner, DEPTH);
        let fire_size = Self::fire_size(inner, &quality);
        let fire_target = Target::new(d, "fire", fire_size, HDR);

        let fire = Fire::new(d, &globals_layout, &sampler, &depth, &quality);
        let sparks = Sparks::new(d, &globals_layout, &sampler, &fire, &quality);
        let post = Post::new(d, &sampler, inner, format, &quality);
        let ui = UiPass::new(d, format, &sampler);

        let mut r = Renderer {
            adapt_snap: 0,
            site: pyrenity_sim::site::Site::Hearth,
            fire_min: FIRE_MIN,
            fire_max: FIRE_MAX,
            device,
            queue,
            format,
            quality,
            size,
            inner,
            globals,
            globals_layout,
            globals_group,
            sampler,
            hdr,
            depth,
            fire_target,
            room_pipe,
            room_vb,
            room_ib,
            room_count: room.indices.len() as u32,
            log_pipe,
            ghost_pipe,
            ghost_inst,
            ghost_mesh_pipe,
            ghost_sheet_pipe,
            ghost_mesh_vb,
            ghost_mesh_ib,
            ghost_mesh_count: 0,
            props_vb,
            props_ib,
            props_count: 0,
            tool_vb,
            tool_ib,
            tool_count,
            treat_vb,
            treat_ib,
            treat_count,
            log_vb,
            log_ib,
            log_count: log_idx.len() as u32,
            log_inst,
            log_inst_cap,
            burn_a,
            burn_b,
            log_group,
            sheet_pipe,
            sheet_vb,
            sheet_ib,
            sheet_group,
            pictures,
            sheet_burns,
            fire,
            sparks,
            post,
            ui,
            frame: 0,
            spawn: Vec::new(),
        };
        r.clear_tile(0);
        r
    }

    fn inner_size(size: (u32, u32), q: &Quality) -> (u32, u32) {
        (
            ((size.0 as f32 * q.render_scale) as u32).max(1),
            ((size.1 as f32 * q.render_scale) as u32).max(1),
        )
    }

    fn fire_size(inner: (u32, u32), q: &Quality) -> (u32, u32) {
        (
            ((inner.0 as f32 * q.fire_scale) as u32).max(1),
            ((inner.1 as f32 * q.fire_scale) as u32).max(1),
        )
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Moves to another place: its scene, and the flame grid's box to match.
    pub fn set_site(&mut self, site: pyrenity_sim::site::Site) {
        if site == self.site {
            return;
        }
        self.site = site;
        let (lo, hi) = match site {
            pyrenity_sim::site::Site::Hearth => (FIRE_MIN, FIRE_MAX),
            pyrenity_sim::site::Site::Castle => (CASTLE_FIRE_MIN, CASTLE_FIRE_MAX),
            pyrenity_sim::site::Site::Campfire | pyrenity_sim::site::Site::Beach => {
                (CAMP_FIRE_MIN, CAMP_FIRE_MAX)
            }
        };
        self.fire_min = lo;
        self.fire_max = hi;
        let room = meshgen::scene(site);
        self.room_vb = gpu::buffer_init(
            &self.device,
            "room vb",
            bytemuck::cast_slice(&room.verts),
            wgpu::BufferUsages::VERTEX,
        );
        self.room_ib = gpu::buffer_init(
            &self.device,
            "room ib",
            bytemuck::cast_slice(&room.indices),
            wgpu::BufferUsages::INDEX,
        );
        self.room_count = room.indices.len() as u32;
    }

    pub fn aspect(&self) -> f32 {
        self.size.0 as f32 / self.size.1.max(1) as f32
    }

    pub fn resize(&mut self, size: (u32, u32)) {
        if size == self.size || size.0 == 0 || size.1 == 0 {
            return;
        }
        self.size = size;
        self.rebuild_targets();
    }

    pub fn set_quality(&mut self, q: Quality) {
        if q == self.quality {
            return;
        }
        let fire_changed = q.fire_dims != self.quality.fire_dims || q.sparks != self.quality.sparks;
        self.quality = q;
        if fire_changed {
            self.fire = Fire::new(
                &self.device,
                &self.globals_layout,
                &self.sampler,
                &self.depth,
                &q,
            );
            self.sparks = Sparks::new(
                &self.device,
                &self.globals_layout,
                &self.sampler,
                &self.fire,
                &q,
            );
        }
        self.rebuild_targets();
    }

    fn rebuild_targets(&mut self) {
        let d = &self.device;
        self.inner = Self::inner_size(self.size, &self.quality);
        self.hdr = Target::new(d, "hdr", self.inner, HDR);
        self.depth = Target::new(d, "depth", self.inner, DEPTH);
        self.fire_target = Target::new(d, "fire", Self::fire_size(self.inner, &self.quality), HDR);
        self.fire.rebind_depth(d, &self.sampler, &self.depth);
        self.post = Post::new(d, &self.sampler, self.inner, self.format, &self.quality);
    }

    /// Writes one log's burn state into its tile of the atlas.
    pub fn upload_tile(&self, t: &LogTile) {
        let x = (t.tile % ATLAS_TILES) * TILE;
        let y = (t.tile / ATLAS_TILES) * TILE;
        for (tex, data) in [(&self.burn_a, &t.a), (&self.burn_b, &t.b)] {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(data),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(t.w * 4),
                    rows_per_image: Some(t.h),
                },
                wgpu::Extent3d {
                    width: t.w,
                    height: t.h,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Tile 0 is fresh, dry, unburned wood with its bark on: for logs that are not burning.
    fn clear_tile(&mut self, tile: u32) {
        let n = (TILE * TILE) as usize;
        let t = LogTile {
            tile,
            w: TILE,
            h: TILE,
            a: vec![[4, 0, 0, 0]; n],
            b: vec![[255, 0, 0, 0]; n],
        };
        self.upload_tile(&t);
    }

    /// Puts a picture (a photo or a note) in a layer. `rgba` is `w` by `h`, at most
    /// PICTURE_SIZE each way.
    pub fn upload_picture(&self, layer: u32, w: u32, h: u32, rgba: &[u8]) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.pictures,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// A sheet's burn state for its layer: BX by BY texels.
    pub fn upload_sheet_burn(&self, layer: u32, data: &[[u8; 4]]) {
        let (w, h) = (
            pyrenity_sim::sheet::BX as u32,
            pyrenity_sim::sheet::BY as u32,
        );
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.sheet_burns,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(data),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Queues sparks to start this frame.
    pub fn spawn_sparks(&mut self, s: &[Spark]) {
        self.spawn.extend_from_slice(s);
    }

    pub fn render(&mut self, target: &wgpu::TextureView, f: &FrameInput) {
        let enc = self.encode(target, f);
        self.queue.submit([enc.finish()]);
    }

    /// Draws the interface over the finished picture.
    pub fn draw_ui(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        ui: &mut crate::ui::Ui,
    ) {
        if ui.quads.is_empty() {
            return;
        }
        if ui.font.dirty {
            ui.font.dirty = false;
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.ui.glyphs,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &ui.font.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(crate::ui::ATLAS),
                    rows_per_image: Some(crate::ui::ATLAS),
                },
                wgpu::Extent3d {
                    width: crate::ui::ATLAS,
                    height: crate::ui::ATLAS,
                    depth_or_array_layers: 1,
                },
            );
        }
        let n = ui.quads.len();
        if n > self.ui.cap {
            self.ui.cap = n.next_power_of_two();
            self.ui.buf = gpu::buffer(
                &self.device,
                "ui quads",
                (self.ui.cap * size_of::<crate::ui::UiQuad>()) as u64,
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            );
        }
        self.queue
            .write_buffer(&self.ui.buf, 0, bytemuck::cast_slice(&ui.quads));
        let (w, h) = self.size;
        self.queue.write_buffer(
            &self.ui.globals,
            0,
            bytemuck::cast_slice(&[w as f32, h as f32, 0.0, 0.0]),
        );
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.ui.pipe);
        rp.set_bind_group(0, &self.ui.group, &[]);
        rp.set_vertex_buffer(0, self.ui.buf.slice(..));
        rp.draw(0..6, 0..n as u32);
    }

    /// Records a frame's work. The caller submits it (and may add more first).
    pub fn encode(&mut self, target: &wgpu::TextureView, f: &FrameInput) -> wgpu::CommandEncoder {
        self.frame += 1;
        let aspect = self.aspect();
        let vp = f.camera.view_proj(aspect);
        let mut lp = [[0.0; 4]; 4];
        let mut lc = [[0.0; 4]; 4];
        for (i, l) in f.lights.iter().enumerate() {
            lp[i] = [l.pos.x, l.pos.y, l.pos.z, l.soft];
            lc[i] = [l.color.x, l.color.y, l.color.z, 0.0];
        }
        let globals = Globals {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            eye: [f.camera.eye.x, f.camera.eye.y, f.camera.eye.z, f.time],
            screen: [
                self.inner.0 as f32,
                self.inner.1 as f32,
                1.0 / self.inner.0 as f32,
                1.0 / self.inner.1 as f32,
            ],
            light_pos: lp,
            light_col: lc,
            ambient: [f.ambient.x, f.ambient.y, f.ambient.z, f.bounce],
            misc: [
                f.exposure,
                f.fire_power,
                self.quality.tier as f32,
                self.frame as f32,
            ],
            site: [
                self.site.index() as f32,
                f.occluders.len().min(16) as f32 * (self.quality.tier > 0) as u32 as f32,
                f.wave,
                0.0,
            ],
            sky_top: [f.sky.top.x, f.sky.top.y, f.sky.top.z, f.sky.day],
            sky_low: [f.sky.low.x, f.sky.low.y, f.sky.low.z, 0.0],
            sun: [f.sky.sun.x, f.sky.sun.y, f.sky.sun.z, 0.0],
            sun_col: [f.sky.sun_col.x, f.sky.sun_col.y, f.sky.sun_col.z, 0.0],
            occluders: {
                let mut o = [[0.0f32; 4]; 32];
                for (k, (a, b, r)) in f.occluders.iter().take(16).enumerate() {
                    o[k * 2] = [a.x, a.y, a.z, *r];
                    o[k * 2 + 1] = [b.x, b.y, b.z, 0.0];
                }
                o
            },
        };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        // Logs.
        let logs = &f.logs[..f.logs.len().min(self.log_inst_cap as usize)];
        if !logs.is_empty() {
            self.queue
                .write_buffer(&self.log_inst, 0, bytemuck::cast_slice(logs));
        }
        if let Some((tip, back)) = f.tool {
            let mut m = meshgen::Mesh::default();
            let end = tip + back * pyrenity_sim::physics::POKER_LEN;
            m.rod(tip, end, 0.009, 8, meshgen::mat::IRON);
            self.queue
                .write_buffer(&self.tool_vb, 0, bytemuck::cast_slice(&m.verts));
        }
        if let Some((at, toast, burning, turn)) = f.marshmallow {
            let m = meshgen::marshmallow(at, toast, burning, turn);
            self.queue
                .write_buffer(&self.treat_vb, 0, bytemuck::cast_slice(&m.verts));
        }
        let ghosts = &f.ghosts[..f.ghosts.len().min(8)];
        if !ghosts.is_empty() {
            self.queue
                .write_buffer(&self.ghost_inst, 0, bytemuck::cast_slice(ghosts));
        }
        self.props_count = 0;
        if let Some(m) = f.props
            && !m.indices.is_empty()
            && m.verts.len() <= PROPS_VERTS
            && m.indices.len() <= PROPS_INDICES
        {
            self.queue
                .write_buffer(&self.props_vb, 0, bytemuck::cast_slice(&m.verts));
            self.queue
                .write_buffer(&self.props_ib, 0, bytemuck::cast_slice(&m.indices));
            self.props_count = m.indices.len() as u32;
        }
        self.ghost_mesh_count = 0;
        if let Some(m) = f.ghost_mesh
            && !m.indices.is_empty()
            && m.verts.len() <= GHOST_VERTS
            && m.indices.len() <= GHOST_INDICES
        {
            self.queue
                .write_buffer(&self.ghost_mesh_vb, 0, bytemuck::cast_slice(&m.verts));
            self.queue
                .write_buffer(&self.ghost_mesh_ib, 0, bytemuck::cast_slice(&m.indices));
            self.ghost_mesh_count = m.indices.len() as u32;
        }
        let max_sheet_verts = (PICTURE_LAYERS * SHEET_X * SHEET_Y) as usize;
        let sheet_verts = &f.sheets[..f.sheets.len().min(max_sheet_verts)];
        if !sheet_verts.is_empty() {
            self.queue
                .write_buffer(&self.sheet_vb, 0, bytemuck::cast_slice(sheet_verts));
        }

        // Sparks waiting to start.
        let spawn = std::mem::take(&mut self.spawn);
        for s in spawn.iter().take(self.sparks.cap as usize) {
            let off = self.sparks.head as u64 * size_of::<Spark>() as u64;
            self.queue
                .write_buffer(&self.sparks.buf, off, bytemuck::bytes_of(s));
            self.sparks.head = (self.sparks.head + 1) % self.sparks.cap;
        }

        let mut enc = self.device.create_command_encoder(&Default::default());

        // Flames and sparks move on the GPU at a steady rate.
        self.fire.pending = (self.fire.pending + f.dt).min(0.1);
        let fire_dt = 1.0 / 60.0;
        let steps = (self.fire.pending / fire_dt) as u32;
        self.fire.pending -= steps as f32 * fire_dt;
        let emitters = &f.emitters[..f.emitters.len().min(self.fire.emit_cap as usize)];
        if f.style == 2 && !f.tongues.is_empty() {
            let t = &f.tongues[..f.tongues.len().min(512)];
            self.queue
                .write_buffer(&self.fire.tongue_buf, 0, bytemuck::cast_slice(t));
        }
        if !emitters.is_empty() {
            self.queue
                .write_buffer(&self.fire.emitters, 0, bytemuck::cast_slice(emitters));
        }
        let (blow_at, blow_dir, blow) = f.blow.unwrap_or((Vec3::ZERO, Vec3::Z, 0.0));
        let dims = self.fire.dims;
        let params = FireParams {
            dims: [dims.0, dims.1, dims.2, self.site.index()],
            box_min: [self.fire_min.x, self.fire_min.y, self.fire_min.z, f.time],
            box_max: [self.fire_max.x, self.fire_max.y, self.fire_max.z, fire_dt],
            misc: [
                emitters.len() as f32,
                f.draft,
                blow,
                self.quality.tier as f32,
            ],
            blow_at: [blow_at.x, blow_at.y, blow_at.z, f.fade],
            blow_dir: [blow_dir.x, blow_dir.y, blow_dir.z, f.rise],
        };
        self.queue
            .write_buffer(&self.fire.params, 0, bytemuck::bytes_of(&params));
        let spark_params = [
            [self.fire_min.x, self.fire_min.y, self.fire_min.z, 0.0],
            [
                self.fire_max.x,
                self.fire_max.y,
                self.fire_max.z,
                f.dt.min(0.05),
            ],
            [self.sparks.cap as f32, 0.0, 0.0, 0.0],
        ];
        self.queue
            .write_buffer(&self.sparks.params, 0, bytemuck::cast_slice(&spark_params));
        {
            let mut cp = enc.begin_compute_pass(&Default::default());
            for _ in 0..steps {
                let g = &self.fire.sim_groups[self.fire.cur];
                cp.set_bind_group(0, g, &[]);
                if !emitters.is_empty() {
                    cp.set_pipeline(&self.fire.splat_pipe);
                    cp.dispatch_workgroups((emitters.len() as u32).div_ceil(64), 1, 1);
                }
                cp.set_pipeline(&self.fire.step_pipe);
                cp.dispatch_workgroups(dims.0.div_ceil(4), dims.1.div_ceil(4), dims.2.div_ceil(4));
                self.fire.cur = 1 - self.fire.cur;
            }
            let ug = gpu::bind(
                &self.device,
                "spark update",
                &self.sparks.update_layout,
                &[
                    self.sparks.params.as_entire_binding(),
                    self.sparks.buf.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&self.fire.vel_views[self.fire.cur]),
                    wgpu::BindingResource::Sampler(&self.sampler),
                ],
            );
            cp.set_pipeline(&self.sparks.update_pipe);
            cp.set_bind_group(0, &self.globals_group, &[]);
            cp.set_bind_group(1, &ug, &[]);
            cp.dispatch_workgroups(self.sparks.cap.div_ceil(64), 1, 1);
        }

        // Room and logs.
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hdr.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_bind_group(0, &self.globals_group, &[]);
            rp.set_pipeline(&self.room_pipe);
            rp.set_vertex_buffer(0, self.room_vb.slice(..));
            rp.set_index_buffer(self.room_ib.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..self.room_count, 0, 0..1);
            if !logs.is_empty() {
                rp.set_pipeline(&self.log_pipe);
                rp.set_bind_group(1, &self.log_group, &[]);
                rp.set_vertex_buffer(0, self.log_vb.slice(..));
                rp.set_vertex_buffer(1, self.log_inst.slice(..));
                rp.set_index_buffer(self.log_ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..self.log_count, 0, 0..logs.len() as u32);
            }
            if let Some((tip, back)) = f.tool {
                rp.set_pipeline(&self.room_pipe);
                rp.set_vertex_buffer(0, self.tool_vb.slice(..));
                rp.set_index_buffer(self.tool_ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..self.tool_count, 0, 0..1);
                let _ = (tip, back);
            }
            if self.props_count > 0 {
                rp.set_pipeline(&self.room_pipe);
                rp.set_vertex_buffer(0, self.props_vb.slice(..));
                rp.set_index_buffer(self.props_ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..self.props_count, 0, 0..1);
            }
            if f.marshmallow.is_some() {
                rp.set_pipeline(&self.room_pipe);
                rp.set_vertex_buffer(0, self.treat_vb.slice(..));
                rp.set_index_buffer(self.treat_ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..self.treat_count, 0, 0..1);
            }
            let per = (SHEET_X * SHEET_Y) as usize;
            let n_sheets = (f.sheets.len() / per).min(PICTURE_LAYERS as usize);
            let n_sheets = n_sheets - (f.ghost_sheet && n_sheets > 0) as usize;
            if n_sheets > 0 {
                rp.set_pipeline(&self.sheet_pipe);
                rp.set_bind_group(1, &self.sheet_group, &[]);
                rp.set_vertex_buffer(0, self.sheet_vb.slice(..));
                rp.set_index_buffer(self.sheet_ib.slice(..), wgpu::IndexFormat::Uint32);
                let count = (SHEET_X - 1) * (SHEET_Y - 1) * 6;
                for k in 0..n_sheets {
                    rp.draw_indexed(0..count, (k * per) as i32, 0..1);
                }
            }
        }

        // Flames, marched at reduced size.
        let draw = DrawParams {
            box_min: [
                self.fire_min.x,
                self.fire_min.y,
                self.fire_min.z,
                f.flame_near,
            ],
            box_max: [
                self.fire_max.x,
                self.fire_max.y,
                self.fire_max.z,
                self.quality.fire_steps as f32,
            ],
            misc: [
                f.flame * if f.style == 2 { 0.55 } else { 1.0 },
                1.0 + f.style.min(1) as f32,
                (self.frame % 64) as f32,
                self.quality.fire_scale,
            ],
            cover: std::array::from_fn(|i| match f.covers.get(i) {
                Some(&(c, r, _)) => [c.x, c.y, c.z, r],
                None => [0.0, -10.0, 0.0, 1.0],
            }),
            cover_k: std::array::from_fn(|i| f.covers.get(i).map_or(0.0, |c| c.2)),
        };
        self.queue
            .write_buffer(&self.fire.draw_params, 0, bytemuck::bytes_of(&draw));
        let fire_group = gpu::bind(
            &self.device,
            "fire draw",
            &self.fire.draw_layout,
            &[
                self.fire.draw_params.as_entire_binding(),
                wgpu::BindingResource::TextureView(&self.fire.vel_views[self.fire.cur]),
                wgpu::BindingResource::TextureView(&self.fire.sca_views[self.fire.cur]),
                wgpu::BindingResource::Sampler(&self.sampler),
                wgpu::BindingResource::TextureView(&self.depth.view),
            ],
        );
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fire"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.fire_target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&self.fire.draw_pipe);
            rp.set_bind_group(0, &self.globals_group, &[]);
            rp.set_bind_group(1, &fire_group, &[]);
            rp.draw(0..3, 0..1);
        }
        let comp_group = gpu::bind(
            &self.device,
            "fire composite",
            &self.fire.comp_layout,
            &[wgpu::BindingResource::TextureView(&self.fire_target.view)],
        );
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hdr.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth.view,
                    depth_ops: None,
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(&self.fire.comp_pipe);
            rp.set_bind_group(0, &self.globals_group, &[]);
            rp.set_bind_group(1, &fire_group, &[]);
            rp.set_bind_group(2, &comp_group, &[]);
            rp.draw(0..3, 0..1);
            if !ghosts.is_empty() {
                rp.set_pipeline(&self.ghost_pipe);
                rp.set_bind_group(0, &self.globals_group, &[]);
                rp.set_bind_group(1, &self.log_group, &[]);
                rp.set_vertex_buffer(0, self.log_vb.slice(..));
                rp.set_vertex_buffer(1, self.ghost_inst.slice(..));
                rp.set_index_buffer(self.log_ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..self.log_count, 0, 0..ghosts.len() as u32);
            }
            let tongues = f.tongues.len().min(512) as u32;
            if f.style == 2 && tongues > 0 {
                rp.set_pipeline(&self.fire.tongue_pipe);
                rp.set_bind_group(0, &self.globals_group, &[]);
                rp.set_bind_group(1, &self.fire.tongue_group, &[]);
                // Two tongues from each clump.
                rp.draw(0..6, 0..tongues * 2);
            }
            let per = (SHEET_X * SHEET_Y) as usize;
            let n_all = (f.sheets.len() / per).min(PICTURE_LAYERS as usize);
            if f.ghost_sheet && n_all > 0 {
                rp.set_pipeline(&self.ghost_sheet_pipe);
                rp.set_bind_group(0, &self.globals_group, &[]);
                rp.set_bind_group(1, &self.sheet_group, &[]);
                rp.set_vertex_buffer(0, self.sheet_vb.slice(..));
                rp.set_index_buffer(self.sheet_ib.slice(..), wgpu::IndexFormat::Uint32);
                let count = (SHEET_X - 1) * (SHEET_Y - 1) * 6;
                rp.draw_indexed(0..count, ((n_all - 1) * per) as i32, 0..1);
            }
            if self.ghost_mesh_count > 0 {
                rp.set_pipeline(&self.ghost_mesh_pipe);
                rp.set_bind_group(0, &self.globals_group, &[]);
                rp.set_vertex_buffer(0, self.ghost_mesh_vb.slice(..));
                rp.set_index_buffer(self.ghost_mesh_ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..self.ghost_mesh_count, 0, 0..1);
            }
            rp.set_pipeline(&self.sparks.draw_pipe);
            rp.set_bind_group(0, &self.globals_group, &[]);
            rp.set_bind_group(1, &self.sparks.draw_group, &[]);
            rp.draw(0..6, 0..self.sparks.cap);
        }

        self.post.run(
            &self.device,
            &self.queue,
            &mut enc,
            &self.hdr,
            target,
            f.exposure,
            f.bloom,
            f.time,
            self.frame,
            if self.adapt_snap > 0 { 0.3 } else { 0.04 },
        );
        self.adapt_snap = self.adapt_snap.saturating_sub(1);
        enc
    }

    /// The eye adjusts quickly for a moment (after a big change in what is seen).
    pub fn snap_exposure(&mut self) {
        self.adapt_snap = 24;
    }

    /// Draws a frame into a new picture and reads it back as RGBA bytes.
    pub fn capture(&mut self, f: &FrameInput) -> Vec<u8> {
        self.capture_with(f, None)
    }

    /// As `capture`, with the interface drawn over it.
    pub fn capture_with(&mut self, f: &FrameInput, ui: Option<&mut crate::ui::Ui>) -> Vec<u8> {
        let (w, h) = self.size;
        let tex = gpu::texture_2d(
            &self.device,
            "capture",
            (w, h),
            self.format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let view = tex.create_view(&Default::default());
        let mut enc = self.encode(&view, f);
        if let Some(ui) = ui {
            self.draw_ui(&mut enc, &view, ui);
        }
        let row = (w * 4).div_ceil(256) * 256;
        let buf = gpu::buffer(
            &self.device,
            "readback",
            (row * h) as u64,
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        );
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([enc.finish()]);
        buf.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let data = buf.slice(..).get_mapped_range().expect("mapped");
        let bgra = matches!(
            self.format,
            wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
        );
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let line = &data[(y * row) as usize..(y * row + w * 4) as usize];
            for px in line.as_chunks::<4>().0 {
                if bgra {
                    out.extend_from_slice(&[px[2], px[1], px[0], 255]);
                } else {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
        }
        out
    }

    /// Runs the flame grid for `secs` without drawing, so a fire starts already burning.
    pub fn warm_fire(&mut self, f: &FrameInput, secs: f32) {
        let frames = (secs * 60.0) as u32;
        for _ in 0..frames {
            let enc = self.encode_fire_only(f);
            self.queue.submit([enc.finish()]);
        }
    }

    fn encode_fire_only(&mut self, f: &FrameInput) -> wgpu::CommandEncoder {
        let emitters = &f.emitters[..f.emitters.len().min(self.fire.emit_cap as usize)];
        if !emitters.is_empty() {
            self.queue
                .write_buffer(&self.fire.emitters, 0, bytemuck::cast_slice(emitters));
        }
        let dims = self.fire.dims;
        let params = FireParams {
            dims: [dims.0, dims.1, dims.2, self.site.index()],
            box_min: [self.fire_min.x, self.fire_min.y, self.fire_min.z, f.time],
            box_max: [
                self.fire_max.x,
                self.fire_max.y,
                self.fire_max.z,
                1.0 / 60.0,
            ],
            misc: [
                emitters.len() as f32,
                f.draft,
                0.0,
                self.quality.tier as f32,
            ],
            blow_at: [0.0, 0.0, 0.0, f.fade],
            blow_dir: [0.0, 0.0, 1.0, f.rise],
        };
        self.queue
            .write_buffer(&self.fire.params, 0, bytemuck::bytes_of(&params));
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut cp = enc.begin_compute_pass(&Default::default());
            let g = &self.fire.sim_groups[self.fire.cur];
            cp.set_bind_group(0, g, &[]);
            if !emitters.is_empty() {
                cp.set_pipeline(&self.fire.splat_pipe);
                cp.dispatch_workgroups((emitters.len() as u32).div_ceil(64), 1, 1);
            }
            cp.set_pipeline(&self.fire.step_pipe);
            cp.dispatch_workgroups(dims.0.div_ceil(4), dims.1.div_ceil(4), dims.2.div_ceil(4));
            self.fire.cur = 1 - self.fire.cur;
        }
        enc
    }

    /// Reads the flame grid back and sums it up, for tuning: per height band, the most
    /// flame, heat and upward speed.
    pub fn fire_stats(&self) -> String {
        let (x, y, z) = self.fire.dims;
        let mut out = String::new();
        let read = |tex: &wgpu::Texture| -> Vec<[f32; 4]> {
            let row = (x * 8).div_ceil(256) * 256;
            let buf = gpu::buffer(
                &self.device,
                "fire readback",
                (row * y * z) as u64,
                wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            );
            let mut enc = self.device.create_command_encoder(&Default::default());
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: Some(y),
                    },
                },
                wgpu::Extent3d {
                    width: x,
                    height: y,
                    depth_or_array_layers: z,
                },
            );
            self.queue.submit([enc.finish()]);
            buf.slice(..)
                .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("poll");
            let data = buf.slice(..).get_mapped_range().expect("mapped");
            let mut v = Vec::with_capacity((x * y * z) as usize);
            for k in 0..z {
                for j in 0..y {
                    let start = ((k * y + j) * row) as usize;
                    for i in 0..x as usize {
                        let o = start + i * 8;
                        let h = |b: usize| half(u16::from_le_bytes([data[o + b], data[o + b + 1]]));
                        v.push([h(0), h(2), h(4), h(6)]);
                    }
                }
            }
            v
        };
        let vel = read(&self.fire.vel[self.fire.cur]);
        let sca = read(&self.fire.sca[self.fire.cur]);
        for j in (0..y).step_by(if y > 40 { 2 } else { 1 }) {
            let mut mf = 0.0f32;
            let mut mh = 0.0f32;
            let mut mv = 0.0f32;
            for k in 0..z {
                for i in 0..x {
                    let n = ((k * y + j) * x + i) as usize;
                    mf = mf.max(sca[n][0]);
                    mh = mh.max(vel[n][3]);
                    mv = mv.max(vel[n][1]);
                }
            }
            out.push_str(&format!(
                "y{j:>3} flame {mf:.3} heat {mh:.3} up {mv:.2}
"
            ));
        }
        out
    }

    pub fn view_proj(&self, cam: &Camera) -> Mat4 {
        cam.view_proj(self.aspect())
    }

    pub fn project(&self, cam: &Camera, p: Vec3) -> Option<glam::Vec2> {
        let c = self.view_proj(cam) * Vec4::new(p.x, p.y, p.z, 1.0);
        if c.w <= 0.0 {
            return None;
        }
        Some(glam::Vec2::new(c.x / c.w, c.y / c.w))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FireParams {
    dims: [u32; 4],
    box_min: [f32; 4],
    box_max: [f32; 4],
    misc: [f32; 4],
    blow_at: [f32; 4],
    blow_dir: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawParams {
    box_min: [f32; 4],
    box_max: [f32; 4],
    misc: [f32; 4],
    cover: [[f32; 4]; MAX_COVERS],
    cover_k: [f32; MAX_COVERS],
}

/// How many sheets of paper the fire shader holds flames down under.
pub const MAX_COVERS: usize = 4;

impl Fire {
    fn new(
        d: &wgpu::Device,
        globals_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        _depth: &Target,
        q: &Quality,
    ) -> Fire {
        let dims = q.fire_dims;
        let usage = wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::COPY_SRC;
        let f16 = wgpu::TextureFormat::Rgba16Float;
        let mk = |l| gpu::texture_3d(d, l, dims, f16, usage);
        let vel = [mk("fire vel a"), mk("fire vel b")];
        let sca = [mk("fire sca a"), mk("fire sca b")];
        let vel_views = [
            vel[0].create_view(&Default::default()),
            vel[1].create_view(&Default::default()),
        ];
        let sca_views = [
            sca[0].create_view(&Default::default()),
            sca[1].create_view(&Default::default()),
        ];
        let cells = (dims.0 * dims.1 * dims.2) as u64;
        let splat = gpu::buffer(d, "fire splat", cells * 16, wgpu::BufferUsages::STORAGE);
        let emit_cap = 4096u32;
        let emitters = gpu::buffer(
            d,
            "fire emitters",
            emit_cap as u64 * size_of::<Emitter>() as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let params = gpu::buffer(
            d,
            "fire params",
            size_of::<FireParams>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let c = wgpu::ShaderStages::COMPUTE;
        let d3 = wgpu::TextureViewDimension::D3;
        let sim_layout = gpu::layout(
            d,
            "fire sim",
            &[
                (0, c, gpu::uniform_entry()),
                (1, c, gpu::storage_entry(true)),
                (2, c, gpu::storage_entry(false)),
                (3, c, gpu::tex_entry(d3, true)),
                (4, c, gpu::tex_entry(d3, true)),
                (5, c, gpu::sampler_entry()),
                (6, c, gpu::storage_tex_entry(f16, d3)),
                (7, c, gpu::storage_tex_entry(f16, d3)),
            ],
        );
        let group = |i: usize| {
            gpu::bind(
                d,
                "fire sim",
                &sim_layout,
                &[
                    params.as_entire_binding(),
                    emitters.as_entire_binding(),
                    splat.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&vel_views[i]),
                    wgpu::BindingResource::TextureView(&sca_views[i]),
                    wgpu::BindingResource::Sampler(sampler),
                    wgpu::BindingResource::TextureView(&vel_views[1 - i]),
                    wgpu::BindingResource::TextureView(&sca_views[1 - i]),
                ],
            )
        };
        let sim_groups = [group(0), group(1)];
        let sim_mod = gpu::shader(d, "fire sim", include_str!("shaders/fire_sim.wgsl"));
        let splat_pipe =
            gpu::compute_pipeline(d, "fire splat", &sim_mod, "splat_emitters", &[&sim_layout]);
        let step_pipe = gpu::compute_pipeline(d, "fire step", &sim_mod, "step", &[&sim_layout]);

        let draw_params = gpu::buffer(
            d,
            "fire draw params",
            size_of::<DrawParams>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let fr = wgpu::ShaderStages::FRAGMENT;
        let draw_layout = gpu::layout(
            d,
            "fire draw",
            &[
                (0, fr, gpu::uniform_entry()),
                (1, fr, gpu::tex_entry(d3, true)),
                (2, fr, gpu::tex_entry(d3, true)),
                (3, fr, gpu::sampler_entry()),
                (4, fr, gpu::depth_entry()),
            ],
        );
        let comp_layout = gpu::layout(
            d,
            "fire composite",
            &[(0, fr, gpu::tex_entry(wgpu::TextureViewDimension::D2, true))],
        );
        let draw_mod = gpu::shader(
            d,
            "fire draw",
            &with_common(include_str!("shaders/fire_draw.wgsl")),
        );
        let draw_pipe = gpu::fullscreen_pipeline(
            d,
            "fire draw",
            &draw_mod,
            "fs_fire",
            &[globals_layout, &draw_layout],
            HDR,
            None,
        );
        // Scene times what the smoke lets through, plus the flames' light.
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::SrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let comp_layout_pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fire composite"),
            bind_group_layouts: &[Some(globals_layout), Some(&draw_layout), Some(&comp_layout)],
            immediate_size: 0,
        });
        let comp_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fire composite"),
            layout: Some(&comp_layout_pl),
            vertex: wgpu::VertexState {
                module: &draw_mod,
                entry_point: Some("vs_full"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &draw_mod,
                entry_point: Some("fs_composite"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        // Real flames: cards drawn from the emitters, added on.
        let tongue_layout = gpu::layout(
            d,
            "tongues",
            &[(0, wgpu::ShaderStages::VERTEX, gpu::storage_entry(true))],
        );
        let tongue_mod = gpu::shader(
            d,
            "tongues",
            &with_common(include_str!("shaders/tongues.wgsl")),
        );
        let tongue_pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tongues"),
            bind_group_layouts: &[Some(globals_layout), Some(&tongue_layout)],
            immediate_size: 0,
        });
        let tongue_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tongues"),
            layout: Some(&tongue_pl),
            vertex: wgpu::VertexState {
                module: &tongue_mod,
                entry_point: Some("vs_tongue"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &tongue_mod,
                entry_point: Some("fs_tongue"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::OVER,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(false)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let tongue_buf = gpu::buffer(
            d,
            "tongues",
            512 * size_of::<Emitter>() as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let tongue_group = gpu::bind(
            d,
            "tongues",
            &tongue_layout,
            &[tongue_buf.as_entire_binding()],
        );
        Fire {
            tongue_pipe,
            tongue_group,
            tongue_buf,
            dims,
            vel,
            sca,
            vel_views,
            sca_views,
            emitters,
            emit_cap,
            params,
            sim_groups,
            splat_pipe,
            step_pipe,
            cur: 0,
            draw_params,
            draw_layout,
            comp_layout,
            draw_pipe,
            comp_pipe,
            pending: 0.0,
        }
    }

    fn rebind_depth(&mut self, _d: &wgpu::Device, _s: &wgpu::Sampler, _depth: &Target) {
        // The draw group is made each frame, so nothing is held to the old depth target.
    }
}

impl Sparks {
    fn new(
        d: &wgpu::Device,
        globals_layout: &wgpu::BindGroupLayout,
        _sampler: &wgpu::Sampler,
        _fire: &Fire,
        q: &Quality,
    ) -> Sparks {
        let cap = q.sparks;
        let buf = gpu::buffer(
            d,
            "sparks",
            cap as u64 * size_of::<Spark>() as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let params = gpu::buffer(
            d,
            "spark params",
            48,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let c = wgpu::ShaderStages::COMPUTE;
        let update_layout = gpu::layout(
            d,
            "spark update",
            &[
                (0, c, gpu::uniform_entry()),
                (1, c, gpu::storage_entry(false)),
                (2, c, gpu::tex_entry(wgpu::TextureViewDimension::D3, true)),
                (3, c, gpu::sampler_entry()),
            ],
        );
        let draw_layout = gpu::layout(
            d,
            "spark draw",
            &[(0, wgpu::ShaderStages::VERTEX, gpu::storage_entry(true))],
        );
        let up_mod = gpu::shader(
            d,
            "embers",
            &with_common(include_str!("shaders/embers.wgsl")),
        );
        let update_pipe = gpu::compute_pipeline(
            d,
            "sparks",
            &up_mod,
            "update",
            &[globals_layout, &update_layout],
        );
        let draw_mod = gpu::shader(
            d,
            "spark draw",
            &with_common(include_str!("shaders/sparks_draw.wgsl")),
        );
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sparks"),
            bind_group_layouts: &[Some(globals_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let draw_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sparks"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &draw_mod,
                entry_point: Some("vs_spark"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &draw_mod,
                entry_point: Some("fs_spark"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR,
                    blend: Some(add),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(depth_state(false)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let draw_group = gpu::bind(d, "spark draw", &draw_layout, &[buf.as_entire_binding()]);
        Sparks {
            buf,
            cap,
            head: 0,
            params,
            update_layout,
            update_pipe,
            draw_pipe,
            draw_group,
        }
    }
}

impl Post {
    fn new(
        d: &wgpu::Device,
        _sampler: &wgpu::Sampler,
        inner: (u32, u32),
        out_format: wgpu::TextureFormat,
        q: &Quality,
    ) -> Post {
        let fr = wgpu::ShaderStages::FRAGMENT;
        let layout = gpu::layout(
            d,
            "post",
            &[
                (0, fr, gpu::uniform_entry()),
                (1, fr, gpu::tex_entry(wgpu::TextureViewDimension::D2, true)),
                (2, fr, gpu::sampler_entry()),
                (3, fr, gpu::tex_entry(wgpu::TextureViewDimension::D2, true)),
                (4, fr, gpu::tex_entry(wgpu::TextureViewDimension::D2, true)),
            ],
        );
        let m = gpu::shader(d, "post", include_str!("shaders/post.wgsl"));
        let lum_pipe = gpu::fullscreen_pipeline(d, "lum", &m, "fs_lum", &[&layout], HDR, None);
        let adapt_pipe =
            gpu::fullscreen_pipeline(d, "adapt", &m, "fs_adapt", &[&layout], HDR, None);
        let lum_now = Target::new(d, "lum now", (1, 1), HDR);
        let adapted = [
            Target::new(d, "adapted a", (1, 1), HDR),
            Target::new(d, "adapted b", (1, 1), HDR),
        ];
        let adapt_params = gpu::buffer(
            d,
            "adapt params",
            32,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let down_first = gpu::fullscreen_pipeline(
            d,
            "bloom down 0",
            &m,
            "fs_down_first",
            &[&layout],
            HDR,
            None,
        );
        let down = gpu::fullscreen_pipeline(d, "bloom down", &m, "fs_down", &[&layout], HDR, None);
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let up = gpu::fullscreen_pipeline(d, "bloom up", &m, "fs_up", &[&layout], HDR, Some(add));
        let final_pipe =
            gpu::fullscreen_pipeline(d, "final", &m, "fs_final", &[&layout], out_format, None);
        let mut levels = Vec::new();
        let mut params = Vec::new();
        let mut size = inner;
        for i in 0..q.bloom_levels {
            size = ((size.0 / 2).max(1), (size.1 / 2).max(1));
            levels.push(Target::new(d, &format!("bloom {i}"), size, HDR));
            params.push(gpu::buffer(
                d,
                "post params",
                32,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ));
            params.push(gpu::buffer(
                d,
                "post params",
                32,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ));
        }
        let final_params = gpu::buffer(
            d,
            "final params",
            32,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        Post {
            layout,
            down_first,
            down,
            up,
            final_pipe,
            levels,
            params,
            final_params,
            lum_pipe,
            adapt_pipe,
            lum_now,
            adapted,
            adapt_params,
            cur: std::cell::Cell::new(0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run(
        &self,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        hdr: &Target,
        out: &wgpu::TextureView,
        exposure: f32,
        bloom: f32,
        time: f32,
        frame: u64,
        adapt: f32,
    ) {
        let sampler = gpu::linear_sampler(d, false);
        let cur = self.cur.get();
        let next = 1 - cur;
        let pass = |enc: &mut wgpu::CommandEncoder,
                    pipe: &wgpu::RenderPipeline,
                    params: &wgpu::Buffer,
                    src: &wgpu::TextureView,
                    extra: &wgpu::TextureView,
                    dst: &wgpu::TextureView,
                    load: bool,
                    eye: &wgpu::TextureView| {
            let group = gpu::bind(
                d,
                "post",
                &self.layout,
                &[
                    params.as_entire_binding(),
                    wgpu::BindingResource::TextureView(src),
                    wgpu::BindingResource::Sampler(&sampler),
                    wgpu::BindingResource::TextureView(extra),
                    wgpu::BindingResource::TextureView(eye),
                ],
            );
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if load {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(pipe);
            rp.set_bind_group(0, &group, &[]);
            rp.draw(0..3, 0..1);
        };
        let texel = |t: &Target| {
            let s = t.tex.size();
            [1.0 / s.width as f32, 1.0 / s.height as f32]
        };
        let old_eye = &self.adapted[cur].view;
        // How bright the view is, and the eye adapting to it.
        pass(
            enc,
            &self.lum_pipe,
            &self.final_params,
            &hdr.view,
            &hdr.view,
            &self.lum_now.view,
            false,
            old_eye,
        );
        q.write_buffer(
            &self.adapt_params,
            0,
            bytemuck::cast_slice(&[adapt, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        );
        pass(
            enc,
            &self.adapt_pipe,
            &self.adapt_params,
            &self.lum_now.view,
            old_eye,
            &self.adapted[next].view,
            false,
            &self.lum_now.view,
        );
        self.cur.set(next);
        let eye = &self.adapted[next].view;
        // Down the chain.
        for i in 0..self.levels.len() {
            let (src, pipe) = if i == 0 {
                (hdr, &self.down_first)
            } else {
                (&self.levels[i - 1], &self.down)
            };
            let t = texel(src);
            q.write_buffer(
                &self.params[i * 2],
                0,
                bytemuck::cast_slice(&[t[0], t[1], 0.0, 0.0, 0.0, 0.0, 0.0, 0.0f32]),
            );
            pass(
                enc,
                pipe,
                &self.params[i * 2],
                &src.view,
                &src.view,
                &self.levels[i].view,
                false,
                eye,
            );
        }
        // And back up, adding each level into the one above.
        for i in (1..self.levels.len()).rev() {
            let t = texel(&self.levels[i]);
            q.write_buffer(
                &self.params[i * 2 + 1],
                0,
                bytemuck::cast_slice(&[t[0], t[1], 0.0, 0.0, 0.0, 0.0, 0.0, 0.0f32]),
            );
            pass(
                enc,
                &self.up,
                &self.params[i * 2 + 1],
                &self.levels[i].view,
                &self.levels[i].view,
                &self.levels[i - 1].view,
                true,
                eye,
            );
        }
        let t = texel(hdr);
        q.write_buffer(
            &self.final_params,
            0,
            bytemuck::cast_slice(&[
                t[0],
                t[1],
                0.3 * bloom,
                exposure,
                time,
                0.55,
                0.012,
                (frame % 1024) as f32,
            ]),
        );
        pass(
            enc,
            &self.final_pipe,
            &self.final_params,
            &hdr.view,
            &self.levels[0].view,
            out,
            false,
            eye,
        );
    }
}

/// The shared log mesh: a grid around and along the side, and two capped ends. Each
/// vertex is (u, v, part, ring): the shader makes the shape.
fn log_mesh() -> (Vec<[f32; 4]>, Vec<u32>) {
    let (nu, nv, nr) = (64u32, 24u32, 5u32);
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for j in 0..=nv {
        for i in 0..=nu {
            v.push([i as f32 / nu as f32, j as f32 / nv as f32, 0.0, 0.0]);
        }
    }
    for j in 0..nv {
        for i in 0..nu {
            let a = j * (nu + 1) + i;
            let b = a + nu + 1;
            idx.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
        }
    }
    for part in [1.0f32, 2.0] {
        let base = v.len() as u32;
        let end = if part > 1.5 { 1.0 } else { 0.0 };
        for r in 0..=nr {
            for i in 0..=nu {
                v.push([i as f32 / nu as f32, end, part, r as f32 / nr as f32]);
            }
        }
        for r in 0..nr {
            for i in 0..nu {
                let a = base + r * (nu + 1) + i;
                let b = a + nu + 1;
                idx.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
            }
        }
    }
    (v, idx)
}

/// An f16 as f32.
fn half(h: u16) -> f32 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as f32;
    if e == 0 {
        s * m * 2f32.powi(-24)
    } else if e == 31 {
        s * f32::INFINITY
    } else {
        s * (1.0 + m / 1024.0) * 2f32.powi(e - 15)
    }
}

struct UiPass {
    pipe: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    globals: wgpu::Buffer,
    glyphs: wgpu::Texture,
    buf: wgpu::Buffer,
    cap: usize,
}

impl UiPass {
    fn new(d: &wgpu::Device, format: wgpu::TextureFormat, sampler: &wgpu::Sampler) -> UiPass {
        let globals = gpu::buffer(
            d,
            "ui globals",
            16,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let glyphs = gpu::texture_2d(
            d,
            "glyphs",
            (crate::ui::ATLAS, crate::ui::ATLAS),
            wgpu::TextureFormat::R8Unorm,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let fr = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let layout = gpu::layout(
            d,
            "ui",
            &[
                (0, fr, gpu::uniform_entry()),
                (1, fr, gpu::tex_entry(wgpu::TextureViewDimension::D2, true)),
                (2, fr, gpu::sampler_entry()),
            ],
        );
        let group = gpu::bind(
            d,
            "ui",
            &layout,
            &[
                globals.as_entire_binding(),
                wgpu::BindingResource::TextureView(&glyphs.create_view(&Default::default())),
                wgpu::BindingResource::Sampler(sampler),
            ],
        );
        let m = gpu::shader(d, "ui", include_str!("shaders/ui.wgsl"));
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &m,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<crate::ui::UiQuad>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &m,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let cap = 1024;
        let buf = gpu::buffer(
            d,
            "ui quads",
            (cap * size_of::<crate::ui::UiQuad>()) as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        UiPass {
            pipe,
            group,
            globals,
            glyphs,
            buf,
            cap,
        }
    }
}
