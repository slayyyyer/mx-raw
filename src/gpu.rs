//! Draws a track and what moves on it with the graphics card. The decals and the marks of tyres are painted onto
//! pictures of the ground first, one of the whole map and two finer ones that follow the camera; the ground is then drawn
//! with those laid over it.
use std::collections::VecDeque;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{DAffine3, DVec2, DVec3, Mat4, Vec3, Vec4};
use rayon::prelude::*;
use wgpu::util::DeviceExt;
use wgpu::*;

use crate::dirt::Ground;
use crate::jm::{Corner, Mesh};
use crate::glare;
use crate::look::{skin, Look, Part};
use crate::pose::{Pose, FRAME};
use crate::track::{Camera, Pic, Res, Track};

const PAINT: TextureFormat = TextureFormat::Rgba8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const CLOSE: [(f64, u32); 2] = [(640.0, 4096), (220.0, 4096)]; // feet a side and pixels a side of the finer paintings
const PIECE: usize = 64; // steps of the height map in one piece of ground
const STRIDES: usize = 7; // drawn with every point, every second, every fourth and so on
const NEAR: f32 = 0.12;
const SHADOW: u32 = 1536; // pixels a side
const UNDER: f64 = 6.5; // feet from the middle of a bike to the edge of its shadow's picture
const AT_ONCE: f64 = 4e8; // pixels to paint before letting the graphics card do something else

pub struct Gpu {
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
}

impl Gpu {
    pub fn new(instance: &Instance, surface: Option<&Surface>) -> Res<Gpu> {
        let want = RequestAdapterOptions { power_preference: PowerPreference::HighPerformance, compatible_surface: surface, ..Default::default() };
        let adapter = pollster::block_on(instance.request_adapter(&want)).ok_or("no graphics card was found that can draw this")?;
        if adapter.get_info().device_type == DeviceType::Cpu {
            return Err("there is no graphics card here, only a slow stand-in for one".into());
        }
        let ask = DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() };
        let (device, queue) = pollster::block_on(adapter.request_device(&ask, None)).map_err(|e| e.to_string())?;
        Ok(Gpu { adapter, device, queue })
    }

    pub fn name(&self) -> String {
        let i = self.adapter.get_info();
        format!("{} ({:?})", i.name, i.backend)
    }

    fn texture(&self, w: u32, h: u32, levels: u32, samples: u32, format: TextureFormat, usage: TextureUsages) -> Texture {
        self.device.create_texture(&TextureDescriptor {
            label: None, size: Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: levels,
            sample_count: samples, dimension: TextureDimension::D2, format, usage, view_formats: &[],
        })
    }

    fn fill(&self, t: &Texture, data: &[u8]) {
        self.part(t, 0, (0, 0, t.width() as usize - 1, t.height() as usize - 1), data);
    }

    /// Fills a part of a picture, or of one of its smaller copies: from one column and row to another.
    fn part(&self, t: &Texture, level: u32, (x0, z0, x1, z1): (usize, usize, usize, usize), data: &[u8]) {
        let (w, h) = ((x1 - x0 + 1) as u32, (z1 - z0 + 1) as u32);
        let bytes = t.format().block_copy_size(None).unwrap() * w;
        self.queue.write_texture(TexelCopyTextureInfo { texture: t, mip_level: level, origin: Origin3d { x: x0 as u32, y: z0 as u32, z: 0 }, aspect: TextureAspect::All }, data,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes), rows_per_image: None }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    }
}

fn levels(w: u32, h: u32) -> u32 {
    w.max(h).ilog2() + 1
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Laid {
    pub mid: [f32; 2],
    pub turn: f32,
    pub size: [f32; 2], // across and along
}

/// A prop in this picture.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Stood {
    at: [f32; 3],
    turn: f32,
    size: [f32; 2], // times the model's own: across and up
    tint: [u8; 4],
}

/// A part of what moves: where each corner goes, how it shines and how solid it is.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Placed {
    rows: [[f32; 4]; 3],
    look: [f32; 4],
}

impl Placed {
    fn new(m: &DAffine3, shine: [f32; 2], solid: f32) -> Placed {
        let (r, t) = (m.matrix3.transpose().to_cols_array_2d(), m.translation.to_array());
        Placed { rows: std::array::from_fn(|i| [r[i][0] as f32, r[i][1] as f32, r[i][2] as f32, t[i] as f32]), look: [shine[0], shine[1], solid, 0.0] }
    }
}

/// A bit of dirt in the air.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Speck {
    pub at: [f32; 3],
    pub size: f32,
    pub colour: [u8; 4],
    pub turn: f32,
}

/// The models of a bike and its rider on the graphics card.
pub struct Dress {
    corners: Buffer,
    index: Buffer,
    pics: Vec<BindGroup>,
    stiff: Vec<(Part, Range<u32>, usize, [f32; 2])>, // which part, its corners, its picture, how it shines
    figure: Vec<(Part, Mesh, usize)>,                // what bends
}

/// A bike with its rider in this picture.
pub struct Actor<'a> {
    pub dress: &'a Dress,
    pub pose: &'a Pose,
    pub own_eyes: bool, // seen from its own head, of which only the arms show
    pub hidden: bool,   // the rider is
    pub solid: f32,     // 1, or less for a ghost, which casts no shadow
}

/// What moves over the track in one picture.
#[derive(Default)]
pub struct Show<'a> {
    pub time: f64, // seconds, for moving pictures
    pub gate: f64, // how far the starting gate stands up, radians
    pub actors: Vec<Actor<'a>>,
    pub specks: Vec<(usize, &'a [Speck])>, // by picture
    pub glare: bool, // whether lights leave their glare on the lens
}

/// One draw of something that moves.
struct Batch<'a> {
    corners: &'a Buffer,
    index: &'a Buffer,
    range: Range<u32>,
    pic: &'a BindGroup,
    placed: u32,
    ghost: bool,
    casts: bool,
}

struct Layer {
    paint: Texture,
    steps: Vec<(TextureView, BindGroup)>, // each smaller copy, and what it is made from
    at: [f32; 4],
}

/// One track on the graphics card.
pub struct Scene {
    pub track: Track,
    top: bool, // whether the sky has a picture for overhead
    pics: Vec<BindGroup>,
    bare: BindGroup,
    laid: Buffer,
    layers: [Layer; 3],
    heights: Texture,
    light: Texture,
    bright: Vec<Vec<f32>>, // what is in it, and in each smaller copy
    bind: BindGroup,
    uniform: Buffer,
    pieces: Vec<([u32; 2], Vec3, Vec3)>, // first step, lowest and highest corner
    pub props: bool,                     // whether to show them
    pub shows: Vec<usize>,               // which face each board shows
    bits: Vec<BindGroup>,
    marks: VecDeque<(usize, Laid)>,      // what tyres left, the oldest first
    shadow: TextureView,
    under: BindGroup,                    // what it takes to draw that
    looks: Vec<BindGroup>,
    corners: Buffer,
    index: Buffer,
}

pub struct Renderer {
    pub gpu: Gpu,
    pub format: TextureFormat,
    pub samples: u32,
    ground: RenderPipeline,
    sky: RenderPipeline,
    decal: RenderPipeline,
    plain: RenderPipeline,
    halve: RenderPipeline,
    solid: RenderPipeline,
    soft: RenderPipeline,
    part: RenderPipeline,
    cast: RenderPipeline,
    speck: RenderPipeline,
    glare: RenderPipeline,
    again: Sampler,
    linear: Sampler,
    smooth: Sampler,
    exact: Sampler,
    index: Buffer,
    ranges: Vec<std::ops::Range<u32>>,
}

/// The triangles of a piece of ground for each stride, with a skirt around each.
fn grid() -> (Vec<u16>, Vec<std::ops::Range<u32>>) {
    let (mut out, mut ranges) = (Vec::new(), Vec::new());
    let at = |i: usize, j: usize| (j * (PIECE + 1) + i) as u16;
    for level in 0..STRIDES {
        let (from, s) = (out.len() as u32, 1 << level);
        for j in (0..PIECE).step_by(s) {
            for i in (0..PIECE).step_by(s) {
                let (a, b, c, d) = (at(i, j), at(i + s, j), at(i, j + s), at(i + s, j + s));
                out.extend([a, b, c, b, d, c]);
            }
        }
        for k in (0..PIECE).step_by(s) {
            for (a, b) in [(at(k, 0), at(k + s, 0)), (at(k, PIECE), at(k + s, PIECE)), (at(0, k), at(0, k + s)), (at(PIECE, k), at(PIECE, k + s))] {
                out.extend([a, b, a + 8192, b, b + 8192, a + 8192]);
            }
        }
        ranges.push(from..out.len() as u32);
    }
    (out, ranges)
}

impl Renderer {
    pub fn new(gpu: Gpu, format: TextureFormat, samples: u32) -> Renderer {
        let d = &gpu.device;
        let draw = d.create_shader_module(include_wgsl!("shader.wgsl"));
        let paint = d.create_shader_module(include_wgsl!("paint.wgsl"));
        let stand = d.create_shader_module(include_wgsl!("props.wgsl"));
        let play = d.create_shader_module(include_wgsl!("play.wgsl"));
        let entry = |binding, visibility, ty| BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let uniform = BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let texture = |filterable| BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable }, view_dimension: TextureViewDimension::D2, multisampled: false,
        };
        let sampler = BindingType::Sampler(SamplerBindingType::Filtering);
        let group = |entries: &[BindGroupLayoutEntry]| d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries });
        let both = ShaderStages::VERTEX_FRAGMENT;
        let mut all = vec![entry(0, both, uniform), entry(1, ShaderStages::VERTEX, texture(false)), entry(6, ShaderStages::FRAGMENT, sampler)];
        all.extend([2, 3, 4, 5, 7, 8, 9, 10, 11, 12].map(|i| entry(i, ShaderStages::FRAGMENT, texture(true))));
        let scene = group(&all);
        let area = group(&[entry(0, both, uniform)]);
        let picture = group(&[entry(0, ShaderStages::FRAGMENT, texture(true)), entry(1, ShaderStages::FRAGMENT, sampler)]);

        let make = |module: &ShaderModule, v: &str, f: &str, groups: &[&BindGroupLayout], format: TextureFormat, buffers: &[VertexBufferLayout],
                    topology: PrimitiveTopology, blend: Option<BlendState>, deep: Option<(bool, CompareFunction, Option<Face>)>, count: u32| {
            let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: groups, push_constant_ranges: &[] });
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(v),
                layout: Some(&layout),
                vertex: VertexState { module, entry_point: Some(v), compilation_options: Default::default(), buffers },
                primitive: PrimitiveState { topology, cull_mode: deep.and_then(|d| d.2), ..Default::default() },
                depth_stencil: deep.map(|(depth_write_enabled, depth_compare, _)| DepthStencilState {
                    format: DEPTH, depth_write_enabled, depth_compare, stencil: Default::default(), bias: Default::default(),
                }),
                multisample: MultisampleState { count, ..Default::default() },
                fragment: Some(FragmentState {
                    module, entry_point: Some(f), compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState { format, blend, write_mask: ColorWrites::ALL })],
                }),
                multiview: None,
                cache: None,
            })
        };
        let list = PrimitiveTopology::TriangleList;
        let piece = VertexBufferLayout { array_stride: 12, step_mode: VertexStepMode::Instance, attributes: &vertex_attr_array![0 => Uint32x3] };
        let laid = VertexBufferLayout { array_stride: 20, step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![0 => Float32x2, 1 => Float32, 2 => Float32x2] };
        let ground = make(&draw, "ground_v", "ground_f", &[&scene], format, &[piece], list, None, Some((true, CompareFunction::Greater, None)), samples);
        let sky = make(&draw, "whole_v", "sky_f", &[&scene], format, &[], list, None, Some((false, CompareFunction::GreaterEqual, None)), samples);
        let decal = make(&paint, "decal_v", "show", &[&area, &picture], PAINT, &[laid], PrimitiveTopology::TriangleStrip,
            Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), None, 1);
        let plain = make(&paint, "bare_v", "show", &[&area, &picture], PAINT, &[], list, None, None, 1);
        let halve = make(&paint, "copy_v", "show", &[&area, &picture], PAINT, &[], list, None, None, 1);

        let corner = VertexBufferLayout { array_stride: 32, step_mode: VertexStepMode::Vertex,
            attributes: &vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2] };
        let stood = VertexBufferLayout { array_stride: 28, step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![3 => Float32x3, 4 => Float32, 5 => Float32x2, 6 => Unorm8x4] };
        let [solid, soft] = [("solid_f", true), ("soft_f", false)].map(|(f, hides)| make(&stand, "prop_v", f, &[&scene, &picture], format,
            &[corner.clone(), stood.clone()], list, Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), Some((hides, CompareFunction::Greater, Some(Face::Back))), samples));
        let placed = VertexBufferLayout { array_stride: 64, step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4] };
        let over = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        // both sides of a part show, and what lies exactly on another, as a number on a jersey, is over it
        let part = make(&play, "part_v", "part_f", &[&scene, &picture], format, &[corner.clone(), placed.clone()], list, over, Some((true, CompareFunction::GreaterEqual, None)), samples);
        let most = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Max };
        let cast = make(&play, "cast_v", "cast_f", &[&area], TextureFormat::R16Float, &[corner, placed], list, Some(BlendState { color: most, alpha: most }), None, 1);
        let dot = VertexBufferLayout { array_stride: 24, step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Unorm8x4, 3 => Float32] };
        let [speck, glare] = [("speck_f", CompareFunction::Greater), ("glare_f", CompareFunction::Always)].map(|(f, deep)|
            make(&play, "speck_v", f, &[&scene, &picture], format, &[dot.clone()], PrimitiveTopology::TriangleStrip, over, Some((false, deep, None)), samples));

        let near = SamplerDescriptor::default();
        let linear = SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: FilterMode::Linear, ..near.clone() };
        let (index, ranges) = grid();
        let index = d.create_buffer_init(&util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&index), usage: BufferUsages::INDEX });
        let smooth = d.create_sampler(&SamplerDescriptor { anisotropy_clamp: 16, ..linear.clone() });
        let on = AddressMode::Repeat;
        let again = d.create_sampler(&SamplerDescriptor { anisotropy_clamp: 16, address_mode_u: on, address_mode_v: on, ..linear.clone() });
        let (linear, exact) = (d.create_sampler(&linear), d.create_sampler(&near));
        Renderer { format, samples, ground, sky, decal, plain, halve, solid, soft, part, cast, speck, glare, again, linear, smooth, exact, index, ranges, gpu }
    }

    fn picture(&self, view: &TextureView, how: &Sampler) -> BindGroup {
        self.gpu.device.create_bind_group(&BindGroupDescriptor {
            label: None, layout: &self.decal.get_bind_group_layout(1), entries: &[
                BindGroupEntry { binding: 0, resource: BindingResource::TextureView(view) },
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(how) },
            ],
        })
    }

    fn alone(&self, b: &Buffer) -> BindGroup {
        self.gpu.device.create_bind_group(&BindGroupDescriptor {
            label: None, layout: &self.decal.get_bind_group_layout(0), entries: &[BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
        })
    }

    fn area(&self, at: [f32; 4]) -> BindGroup {
        self.alone(&self.buffer(&at, BufferUsages::UNIFORM))
    }

    /// Hands some numbers to the graphics card, or a few zeros if there are none.
    fn buffer<T: Pod>(&self, data: &[T], usage: BufferUsages) -> Buffer {
        let data: &[u8] = if data.is_empty() { &[0; 64] } else { bytemuck::cast_slice(data) };
        self.gpu.device.create_buffer_init(&util::BufferInitDescriptor { label: None, contents: data, usage })
    }

    /// Each smaller copy of a picture, and the one it is made from.
    fn steps(&self, t: &Texture) -> Vec<(TextureView, BindGroup)> {
        let view = |level| t.create_view(&TextureViewDescriptor { base_mip_level: level, mip_level_count: Some(1), ..Default::default() });
        (1..t.mip_level_count()).map(|l| (view(l), self.picture(&view(l - 1), &self.linear))).collect()
    }

    /// Fills in the smaller copies of a picture, or a part of them: from one pixel across and down to another.
    fn shrink(&self, e: &mut CommandEncoder, size: (u32, u32), steps: &[(TextureView, BindGroup)], part: Option<[u32; 4]>) {
        let none = self.area([0.0; 4]);
        for (k, (to, from)) in steps.iter().enumerate() {
            let l = k as u32 + 1;
            let mut p = pass(e, to, if part.is_some() { LoadOp::Load } else { LoadOp::Clear(Color::TRANSPARENT) });
            if let Some([x0, y0, x1, y1]) = part {
                let ((a, w), (b, h)) = (span(x0, x1, l, size.0), span(y0, y1, l, size.1));
                p.set_scissor_rect(a, b, w, h);
            }
            p.set_pipeline(&self.halve);
            p.set_bind_group(0, &none, &[]);
            p.set_bind_group(1, from, &[]);
            p.draw(0..3, 0..1);
        }
    }

    fn upload(&self, e: &mut CommandEncoder, p: &Pic, small: bool) -> Texture {
        let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
        let t = self.gpu.texture(p.w, p.h, if small { levels(p.w, p.h) } else { 1 }, 1, PAINT, usage);
        self.gpu.fill(&t, &p.px);
        self.shrink(e, (p.w, p.h), &self.steps(&t), None);
        t
    }

    /// A picture with its smaller copies, ready to be drawn with.
    fn shown(&self, p: &Pic, again: bool) -> BindGroup {
        let mut e = self.begin();
        let t = self.upload(&mut e, p, true);
        self.gpu.queue.submit([e.finish()]);
        self.picture(&t.create_view(&Default::default()), if again { &self.again } else { &self.smooth })
    }

    fn begin(&self) -> CommandEncoder {
        self.gpu.device.create_command_encoder(&Default::default())
    }

    /// Puts the models of a bike and its rider on the graphics card.
    pub fn dress(&self, look: Look) -> Dress {
        let (mut corners, mut index, mut stiff, mut figure) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for p in look.pieces {
            if matches!(p.part, Part::Rigid(_) | Part::Head) {
                let (base, first) = (corners.len() as u32, index.len() as u32);
                corners.extend(p.mesh.corners);
                index.extend(p.mesh.index.iter().map(|k| k + base));
                stiff.push((p.part, first..index.len() as u32, p.pic, [p.mesh.shine[0], p.mesh.shine[1]]));
            } else {
                figure.push((p.part, p.mesh, p.pic));
            }
        }
        Dress { corners: self.buffer(&corners, BufferUsages::VERTEX), index: self.buffer(&index, BufferUsages::INDEX), pics: look.pics.iter().map(|p| self.shown(p, false)).collect(), stiff, figure }
    }

    /// Puts a track on the graphics card. The pictures it was read with are let go.
    pub fn scene(&self, mut track: Track) -> Res<Scene> {
        let (d, limits) = (&self.gpu.device, self.gpu.device.limits());
        let (n, side) = (track.n as u32, limits.max_texture_dimension_2d);
        if n > side || track.bare.w > side {
            return Err(format!("its height map is {n} pixels a side; this graphics card stops at {side}"));
        }
        let from = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let whole = |t: &Texture| t.create_view(&Default::default());
        let heights = self.gpu.texture(n, n, 1, 1, TextureFormat::R32Float, from);
        self.gpu.fill(&heights, bytemuck::cast_slice(&track.h));
        let light = self.gpu.texture(n, n, levels(n, n), 1, TextureFormat::R16Float, from);
        let pics = std::mem::take(&mut track.pics).iter().map(|p| self.shown(p, false)).collect();
        let looks = std::mem::take(&mut track.props.pics).iter().zip(&track.props.repeat).map(|(p, again)| self.shown(p, *again)).collect();
        let bits = std::mem::take(&mut track.bits).iter().map(|p| self.shown(p, false)).collect();
        let mut e = self.begin();
        let bare = self.picture(&whole(&self.upload(&mut e, &track.bare, false)), &self.exact);
        let top = track.sky[4].is_some();
        let sky = std::mem::take(&mut track.sky).map(|p| whole(&self.upload(&mut e, &p.unwrap_or(Pic::dot(crate::track::BACKDROP)), false)));
        self.gpu.queue.submit([e.finish()]);

        let laid: Vec<Laid> = track.decals.iter().map(|d| Laid { mid: [d.x, d.z], turn: d.turn, size: [d.wide, d.high] }).collect();
        let laid = self.buffer(&laid, BufferUsages::VERTEX);
        let layer = |px: u32| {
            let paint = self.gpu.texture(px, px, levels(px, px), 1, PAINT, TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT);
            Layer { steps: self.steps(&paint), paint, at: [0.0, 0.0, 1.0, 0.0] }
        };
        let layers = [layer((8.0 * track.world).clamp(64.0, side.min(8192) as f64) as u32), layer(CLOSE[0].1), layer(CLOSE[1].1)];
        let uniform = d.create_buffer(&BufferDescriptor { label: None, size: 320, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let shadow = whole(&self.gpu.texture(SHADOW, SHADOW, 1, 1, TextureFormat::R16Float, TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT));
        let views = [whole(&heights), whole(&light), whole(&layers[0].paint), whole(&layers[1].paint), whole(&layers[2].paint)];
        let mut entries = vec![BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            BindGroupEntry { binding: 6, resource: BindingResource::Sampler(&self.smooth) }, BindGroupEntry { binding: 11, resource: BindingResource::TextureView(&shadow) }];
        for (i, v) in views.iter().enumerate() {
            entries.push(BindGroupEntry { binding: i as u32 + 1, resource: BindingResource::TextureView(v) });
        }
        for (i, v) in sky.iter().enumerate() {
            entries.push(BindGroupEntry { binding: [7, 8, 9, 10, 12][i], resource: BindingResource::TextureView(v) });
        }
        let bind = d.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.ground.get_bind_group_layout(0), entries: &entries });

        let (n, across) = (track.n, (track.n - 1).div_ceil(PIECE));
        let pieces = (0..across * across).into_par_iter().map(|k| {
            let (j0, i0) = (k / across * PIECE, k % across * PIECE);
            let (j1, i1) = ((j0 + PIECE).min(n - 1), (i0 + PIECE).min(n - 1));
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for j in j0..=j1 {
                for &h in &track.h[j * n + i0..=j * n + i1] {
                    (lo, hi) = (lo.min(h), hi.max(h));
                }
            }
            let s = track.scale as f32;
            // a little more room up and down, because wheels move the ground
            ([i0 as u32, j0 as u32], Vec3::new(i0 as f32 * s, lo - 3.0, j0 as f32 * s), Vec3::new(i1 as f32 * s, hi + 3.0, j1 as f32 * s))
        }).collect();
        let (corners, index) = (std::mem::take(&mut track.props.corners), std::mem::take(&mut track.props.index));
        let most = limits.max_buffer_size as usize;
        if corners.len() * 32 > most || index.len() * 4 > most {
            return Err("its models are more than this graphics card can hold".into());
        }
        let (corners, index) = (self.buffer(&corners, BufferUsages::VERTEX), self.buffer(&index, BufferUsages::INDEX));

        let mut bright = vec![(0..n * n).into_par_iter().map(|k| track.facing(k / n, k % n)).collect::<Vec<f32>>()];
        for l in 1..light.mip_level_count() {
            let (wide, side) = ((n >> (l - 1)).max(1), (n >> l).max(1));
            let last = &bright[l as usize - 1];
            let next = (0..side * side).into_par_iter().map(|k| quarter(last, wide, k / side, k % side)).collect();
            bright.push(next);
        }
        let shows = track.props.boards.iter().map(|b| b.pic).collect();
        let under = self.alone(&uniform);
        let mut s = Scene { track, top, props: true, shows, looks, bits, marks: VecDeque::new(), shadow, under, corners, index, pics, bare, laid, layers, heights, light, bright, bind, uniform, pieces };
        for l in 0..s.bright.len() {
            let side = (n >> l).max(1);
            self.brighten(&s, l, (0, 0, side - 1, side - 1));
        }
        let world = s.track.world;
        self.paint(&mut s, 0, DVec2::ZERO, world);
        Ok(s)
    }

    /// Hands a part of the light to the graphics card: from one column and row of a copy to another.
    fn brighten(&self, s: &Scene, level: usize, (x0, z0, x1, z1): (usize, usize, usize, usize)) {
        let side = (s.track.n >> level).max(1);
        let data: Vec<u16> = (z0..=z1).into_par_iter().flat_map_iter(|i| s.bright[level][i * side + x0..=i * side + x1].iter().map(|&v| half(v))).collect();
        self.gpu.part(&s.light, level as u32, (x0, z0, x1, z1), bytemuck::cast_slice(&data));
    }

    /// Takes over the ground where it has been dug: from one column and row to another.
    pub fn dug(&self, s: &mut Scene, g: &Ground, (x0, z0, x1, z1): (usize, usize, usize, usize)) {
        let n = s.track.n;
        for i in z0..=z1 {
            s.track.h[i * n + x0..=i * n + x1].copy_from_slice(&g.h[i * n + x0..=i * n + x1]);
        }
        let rows: Vec<f32> = (z0..=z1).flat_map(|i| s.track.h[i * n + x0..=i * n + x1].iter().copied()).collect();
        self.gpu.part(&s.heights, 0, (x0, z0, x1, z1), bytemuck::cast_slice(&rows));
        // the slope changes one further all round
        let (mut a, mut b, mut c, mut d) = (x0.saturating_sub(1), z0.saturating_sub(1), (x1 + 1).min(n - 1), (z1 + 1).min(n - 1));
        for l in 0..s.bright.len() {
            let side = (n >> l).max(1);
            if l > 0 {
                (a, b, c, d) = ((a / 2).min(side - 1), (b / 2).min(side - 1), (c / 2).min(side - 1), (d / 2).min(side - 1));
            }
            for i in b..=d {
                for j in a..=c {
                    s.bright[l][i * side + j] = if l == 0 { s.track.facing(i, j) } else { quarter(&s.bright[l - 1], (n >> (l - 1)).max(1), i, j) };
                }
            }
            self.brighten(s, l, (a, b, c, d));
        }
    }

    /// Paints the bare ground, every decal on it and what tyres left, in order, into one of the paintings.
    fn paint(&self, s: &mut Scene, which: usize, from: DVec2, side: f64) {
        s.layers[which].at = [from.x as f32, from.y as f32, side as f32, 1.0];
        let l = &s.layers[which];
        let area = self.area([l.at[0], l.at[1], l.at[2], s.track.world as f32]);
        let top = l.paint.create_view(&TextureViewDescriptor { mip_level_count: Some(1), ..Default::default() });
        let (mut e, mut todo, finer) = (self.begin(), 0.0, (l.paint.width() as f64 / side).powi(2));
        {
            let mut p = pass(&mut e, &top, LoadOp::Clear(Color::BLACK));
            p.set_pipeline(&self.plain);
            p.set_bind_group(0, &area, &[]);
            p.set_bind_group(1, &s.bare, &[]);
            p.draw(0..3, 0..1);
        }
        let (lo, hi) = (from.as_vec2(), (from + side).as_vec2());
        let seen = |k: usize| {
            let d = &s.track.decals[k];
            let r = d.wide.hypot(d.high) / 2.0;
            d.x + r > lo.x && d.x - r < hi.x && d.z + r > lo.y && d.z - r < hi.y
        };
        let (mut k, n) = (0, s.track.decals.len());
        while k < n {
            {
                let mut p = pass(&mut e, &top, LoadOp::Load);
                p.set_pipeline(&self.decal);
                p.set_bind_group(0, &area, &[]);
                p.set_vertex_buffer(0, s.laid.slice(..));
                while k < n && todo < AT_ONCE {
                    if !seen(k) {
                        k += 1;
                        continue;
                    }
                    let (first, pic) = (k, s.track.decals[k].pic);
                    while k < n && s.track.decals[k].pic == pic && todo < AT_ONCE && seen(k) {
                        let d = &s.track.decals[k];
                        todo += (d.wide as f64 * d.high as f64).min(side * side) * finer;
                        k += 1;
                    }
                    p.set_bind_group(1, &s.pics[pic], &[]);
                    p.draw(0..4, first as u32..k as u32);
                }
            }
            if todo >= AT_ONCE {
                self.gpu.queue.submit([std::mem::replace(&mut e, self.begin()).finish()]);
                self.gpu.device.poll(Maintain::Wait);
                todo = 0.0;
            }
        }
        self.mark(&mut e, s, which, 0);
        let px = l.paint.width();
        self.shrink(&mut e, (px, px), &l.steps, None);
        self.gpu.queue.submit([e.finish()]);
    }

    /// Paints the marks of tyres from one on, and says which pixels they lie on.
    fn mark(&self, e: &mut CommandEncoder, s: &Scene, which: usize, first: usize) -> Option<[u32; 4]> {
        let l = &s.layers[which];
        let ([x, z, side, _], px) = (l.at, l.paint.width() as f32);
        let some: Vec<&(usize, Laid)> = s.marks.range(first..).filter(|(_, m)| {
            let r = m.size[0].hypot(m.size[1]) / 2.0;
            m.mid[0] + r > x && m.mid[0] - r < x + side && m.mid[1] + r > z && m.mid[1] - r < z + side
        }).collect();
        if some.is_empty() {
            return None;
        }
        let laid = self.buffer(&some.iter().map(|m| m.1).collect::<Vec<_>>(), BufferUsages::VERTEX);
        let area = self.area([x, z, side, s.track.world as f32]);
        let top = l.paint.create_view(&TextureViewDescriptor { mip_level_count: Some(1), ..Default::default() });
        let mut p = pass(e, &top, LoadOp::Load);
        p.set_pipeline(&self.decal);
        p.set_bind_group(0, &area, &[]);
        p.set_vertex_buffer(0, laid.slice(..));
        let mut at = 0;
        for same in some.chunk_by(|a, b| a.0 == b.0) {
            p.set_bind_group(1, &s.bits[same[0].0], &[]);
            p.draw(0..4, at..at + same.len() as u32);
            at += same.len() as u32;
        }
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for (_, m) in &some {
            let (r, mid) = (m.size[0].hypot(m.size[1]) / 2.0, Vec3::new(m.mid[0] - x, m.mid[1] - z, 0.0));
            (lo, hi) = (lo.min(mid - r), hi.max(mid + r));
        }
        let of = |v: f32| (v / side * px).clamp(0.0, px - 1.0) as u32;
        Some([of(lo.x), of(lo.y), of(hi.x), of(hi.y)])
    }

    /// Lays new marks on the ground, and forgets the oldest past so many.
    pub fn stain(&self, s: &mut Scene, new: impl IntoIterator<Item = (usize, Laid)>, most: usize) {
        let was = s.marks.len();
        s.marks.extend(new);
        let new = s.marks.len() - was;
        if new == 0 {
            return;
        }
        let first = s.marks.len() - new;
        let mut e = self.begin();
        for k in (0..3).filter(|&k| s.layers[k].at[3] > 0.0) {
            if let Some(part) = self.mark(&mut e, s, k, first) {
                let px = s.layers[k].paint.width();
                self.shrink(&mut e, (px, px), &s.layers[k].steps, Some(part));
            }
        }
        self.gpu.queue.submit([e.finish()]);
        while s.marks.len() > most {
            s.marks.pop_front();
        }
    }

    /// Paints the ground around a place finer, unless that is still done from last time.
    pub fn focus(&self, s: &mut Scene, at: Option<DVec2>) {
        for (i, (side, px)) in CLOSE.into_iter().enumerate() {
            let (which, side) = (i + 1, side.min(s.track.world));
            let coarser = s.layers[0].paint.width() as f64 / s.track.world;
            let Some(at) = at.filter(|_| px as f64 / side > 1.1 * coarser) else {
                s.layers[which].at[3] = 0.0;
                continue;
            };
            let from = (at - side / 2.0).clamp(DVec2::ZERO, DVec2::splat(s.track.world - side));
            let [x, z, _, done] = s.layers[which].at.map(f64::from);
            if done == 0.0 || (from - DVec2::new(x, z)).abs().max_element() > side * 0.12 {
                self.paint(s, which, from, side);
                return; // the other one can wait for the next picture
            }
        }
    }

    pub fn target(&self, w: u32, h: u32) -> Target {
        let to = TextureUsages::RENDER_ATTACHMENT;
        let view = |t: Texture| t.create_view(&Default::default());
        Target {
            deep: view(self.gpu.texture(w, h, 1, self.samples, DEPTH, to)),
            many: (self.samples > 1).then(|| view(self.gpu.texture(w, h, 1, self.samples, self.format, to))),
            w, h,
        }
    }

    /// Draws what a camera sees, or with none the whole map from straight above.
    pub fn draw(&self, e: &mut CommandEncoder, s: &Scene, c: Option<&Camera>, sky: bool, show: &Show, to: &TextureView, t: &Target) {
        let world = s.track.world as f32;
        let (eye, ahead, right, up, view, px) = match c {
            Some(c) => {
                let (ahead, right, up) = c.axes();
                let k = (c.fov.to_radians() / 2.0).tan();
                let tall = k * t.h as f64 / t.w as f64;
                let look = Mat4::look_to_rh(c.eye.as_vec3(), ahead.as_vec3(), up.as_vec3());
                let lens = Mat4::perspective_infinite_reverse_rh(2.0 * (tall.atan() as f32), t.w as f32 / t.h as f32, NEAR);
                (c.eye.as_vec3(), ahead.as_vec3(), (right * k).as_vec3(), (up * tall).as_vec3(), lens * look, (2.0 * k / t.w as f64) as f32)
            }
            None => {
                let (lo, hi) = s.pieces.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1.y), b.max(p.2.y)));
                let look = Mat4::look_to_rh(Vec3::new(0.0, hi + 10.0, 0.0), Vec3::NEG_Y, Vec3::NEG_Z);
                let lens = Mat4::orthographic_rh(0.0, world, -world, 0.0, hi - lo + 100.0, 0.0);
                (Vec3::ZERO, Vec3::NEG_Y, Vec3::X, Vec3::NEG_Z, lens * look, world / t.w as f32)
            }
        };
        let [way, sun, shade] = s.track.sun;
        let sunward = Vec3::from(way).normalize_or(Vec3::Y);
        let under = show.actors.iter().find(|a| a.solid == 1.0).map(|a| a.pose.parts[FRAME].translation.as_vec3());
        // the shadow's picture: across, down and toward the sun from the middle of the bike
        let across = sunward.cross(Vec3::Y).normalize_or(Vec3::X);
        let (k, from) = (0.5 / UNDER as f32, under.unwrap_or(Vec3::ZERO));
        let rows = [(across * k, 0.5), (across.cross(sunward) * -k, 0.5), (sunward, 0.0), (Vec3::ZERO, 1.0)].map(|(v, w)| v.extend(w - v.dot(from)));
        let cast = Mat4::from_cols(rows[0], rows[1], rows[2], rows[3]).transpose();

        let mut u: Vec<f32> = view.to_cols_array().to_vec();
        let four = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
        for v in [four(eye, 1.0), four(sun.into(), under.is_some() as u8 as f32), four(shade.into(), 0.0), [world, s.track.scale as f32, s.track.n as f32, if sky { 1.0 + s.top as u8 as f32 } else { 0.0 }],
                  s.layers[0].at, s.layers[1].at, s.layers[2].at, four(ahead, 0.0), four(right, 0.0), four(up, 0.0), four(sunward, 0.0)] {
            u.extend(v);
        }
        u.extend(cast.to_cols_array());
        let [r, g, b, thick] = s.track.fog;
        u.extend([r, g, b, if c.is_some() { thick } else { 0.0 }]);
        self.gpu.queue.write_buffer(&s.uniform, 0, bytemuck::cast_slice(&u));

        // each piece in view, with as many points as show: about one every pixel and a half
        let rows: [Vec4; 4] = std::array::from_fn(|i| view.row(i));
        let planes = [rows[3] + rows[0], rows[3] - rows[0], rows[3] + rows[1], rows[3] - rows[1]];
        let mut by: [Vec<[u32; 3]>; STRIDES] = Default::default();
        for (first, lo, hi) in &s.pieces {
            if planes.iter().any(|p| {
                let far = Vec3::select(p.truncate().cmpgt(Vec3::ZERO), *hi, *lo);
                p.truncate().dot(far) + p.w < 0.0
            }) {
                continue;
            }
            let size = if c.is_some() { (eye.clamp(*lo, *hi) - eye).length() * px } else { px };
            let level = ((size * 1.5 / s.track.scale as f32).max(1.0).log2() as usize).min(STRIDES - 1);
            by[level].push([first[0], first[1], 1 << level]);
        }
        let pieces = self.buffer(&by.concat(), BufferUsages::VERTEX);
        let (stood, batches) = self.stood(s, c, eye, ahead, &planes, px, show.time);

        // what moves
        let (mut placed, mut bent, mut bent_index) = (Vec::<Placed>::new(), Vec::<Corner>::new(), Vec::<u32>::new());
        let mut bends = Vec::new();
        for (a, m) in show.actors.iter().flat_map(|a| a.dress.figure.iter().map(move |m| (a, m))) {
            if a.hidden || m.0 == if a.own_eyes { Part::Body } else { Part::Arms } || a.own_eyes && m.0 == Part::Back {
                bends.push(None);
                continue;
            }
            let (base, first) = (bent.len() as u32, bent_index.len() as u32);
            skin(&m.1, &a.pose.bones, &mut bent);
            bent_index.extend(m.1.index.iter().map(|k| k + base));
            bends.push(Some(first..bent_index.len() as u32));
        }
        let (bent, bent_index) = (self.buffer(&bent, BufferUsages::VERTEX), self.buffer(&bent_index, BufferUsages::INDEX));
        let mut parts: Vec<Batch> = Vec::new();
        for (k, p) in s.track.props.props[s.track.props.gate.clone()].iter().enumerate().filter(|_| s.props && c.is_some()) {
            // it lies flat in its model, and stands up about the line it hinges on
            let m = DAffine3::from_translation(p.at.as_dvec3()) * DAffine3::from_rotation_y(p.turn as f64) * DAffine3::from_rotation_x(-show.gate);
            placed.push(Placed::new(&m, [1.0, 0.0], 1.0));
            let range = s.track.props.models[p.model].levels.first().map_or(0..0, |l| l.1.clone());
            parts.push(Batch { corners: &s.corners, index: &s.index, range, pic: &s.looks[s.track.props.shown(p.pic, show.time)], placed: k as u32, ghost: false, casts: false });
        }
        let mut bends = bends.into_iter();
        for a in &show.actors {
            let (ghost, casts) = (a.solid < 1.0, a.solid == 1.0);
            for (part, range, pic, shine) in &a.dress.stiff {
                let at = match part {
                    Part::Rigid(k) => &a.pose.parts[*k],
                    _ if a.own_eyes || a.hidden => continue,
                    _ => &a.pose.head,
                };
                placed.push(Placed::new(at, *shine, a.solid as f32));
                parts.push(Batch { corners: &a.dress.corners, index: &a.dress.index, range: range.clone(), pic: &a.dress.pics[*pic], placed: placed.len() as u32 - 1, ghost, casts });
            }
            for (part, mesh, pic) in &a.dress.figure {
                let Some(range) = bends.next().flatten() else { continue };
                let mut own = Placed::new(&DAffine3::IDENTITY, [mesh.shine[0], mesh.shine[1]], a.solid as f32);
                own.look[3] = (*part == Part::Back) as u8 as f32; // its picture does not begin again past its edges
                placed.push(own);
                parts.push(Batch { corners: &bent, index: &bent_index, range, pic: &a.dress.pics[*pic], placed: placed.len() as u32 - 1, ghost, casts });
            }
        }
        let placed = self.buffer(&placed, BufferUsages::VERTEX);
        let all: Vec<Speck> = show.specks.iter().flat_map(|s| s.1.iter().copied()).collect();
        let specks = self.buffer(&all, BufferUsages::VERTEX);
        let lights = c.filter(|_| show.glare).map_or(vec![], |c| glare::laid(&s.track.glare, c, t.w as f64 / t.h as f64, |eye, way, far| s.track.clear(eye, way, far)));
        let lens = self.buffer(&lights.iter().map(|l| l.1).collect::<Vec<_>>(), BufferUsages::VERTEX);
        let lay = |p: &mut RenderPass, b: &Batch, pictures: bool| {
            p.set_vertex_buffer(0, b.corners.slice(..));
            p.set_vertex_buffer(1, placed.slice(..));
            p.set_index_buffer(b.index.slice(..), IndexFormat::Uint32);
            if pictures {
                p.set_bind_group(1, b.pic, &[]);
            }
            p.draw_indexed(b.range.clone(), 0, b.placed..b.placed + 1);
        };
        if under.is_some() {
            let mut p = pass(e, &s.shadow, LoadOp::Clear(Color { r: -1000.0, g: 0.0, b: 0.0, a: 0.0 }));
            p.set_pipeline(&self.cast);
            p.set_bind_group(0, &s.under, &[]);
            parts.iter().filter(|b| b.casts).for_each(|b| lay(&mut p, b, false));
        }

        let mut p = e.begin_render_pass(&RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(RenderPassColorAttachment {
                view: t.many.as_ref().unwrap_or(to), resolve_target: t.many.as_ref().map(|_| to),
                ops: Operations { load: LoadOp::Clear(Color::BLACK), store: if t.many.is_some() { StoreOp::Discard } else { StoreOp::Store } },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &t.deep, depth_ops: Some(Operations { load: LoadOp::Clear(0.0), store: StoreOp::Discard }), stencil_ops: None,
            }),
            ..Default::default()
        });
        p.set_bind_group(0, &s.bind, &[]);
        p.set_pipeline(&self.ground);
        p.set_vertex_buffer(0, pieces.slice(..));
        p.set_index_buffer(self.index.slice(..), IndexFormat::Uint16);
        let mut from = 0;
        for (level, some) in by.iter().enumerate() {
            let to = from + some.len() as u32;
            if to > from {
                p.draw_indexed(self.ranges[level].clone(), 0, from..to);
            }
            from = to;
        }
        p.set_pipeline(&self.sky);
        p.draw(0..3, 0..1);
        let props = |p: &mut RenderPass, how: &RenderPipeline| {
            let Some(stood) = &stood else { return };
            p.set_vertex_buffer(0, s.corners.slice(..));
            p.set_vertex_buffer(1, stood.slice(..));
            p.set_index_buffer(s.index.slice(..), IndexFormat::Uint32);
            p.set_pipeline(how);
            for (pic, corners, some) in &batches {
                p.set_bind_group(1, &s.looks[*pic], &[]);
                p.draw_indexed(corners.clone(), 0, some.clone());
            }
        };
        props(&mut p, &self.solid);
        p.set_pipeline(&self.part);
        parts.iter().filter(|b| !b.ghost).for_each(|b| lay(&mut p, b, true));
        props(&mut p, &self.soft);
        p.set_pipeline(&self.part);
        parts.iter().filter(|b| b.ghost).for_each(|b| lay(&mut p, b, true));
        p.set_pipeline(&self.speck);
        p.set_vertex_buffer(0, specks.slice(..));
        let mut from = 0;
        for (pic, some) in &show.specks {
            let to = from + some.len() as u32;
            if to > from {
                p.set_bind_group(1, &s.bits[*pic], &[]);
                p.draw(0..4, from..to);
            }
            from = to;
        }
        p.set_pipeline(&self.glare);
        p.set_vertex_buffer(0, lens.slice(..));
        for (k, (pic, _)) in lights.iter().enumerate() {
            p.set_bind_group(1, &s.bits[*pic], &[]);
            p.draw(0..4, k as u32..k as u32 + 1);
        }
    }

    /// The props in view, those with the same picture and model together: picture, corners, and which of the buffer.
    #[allow(clippy::type_complexity, clippy::too_many_arguments)]
    fn stood(&self, s: &Scene, c: Option<&Camera>, eye: Vec3, ahead: Vec3, planes: &[Vec4], px: f32, time: f64) -> (Option<Buffer>, Vec<(usize, Range<u32>, Range<u32>)>) {
        if !s.props {
            return (None, vec![]);
        }
        let (all, world) = (&s.track.props, s.track.world as f32);
        let away = c.is_none() || eye.x < 0.0 || eye.z < 0.0 || eye.x > world || eye.z > world;
        // how far off a ball is, unless it is out of view or smaller than half a pixel
        let far = |mid: Vec3, reach: f32| {
            let off = (mid - eye).length();
            let small = if c.is_some() { reach < 0.25 * px * off } else { reach < 0.25 * px };
            (!small && planes.iter().all(|p| p.truncate().dot(mid) + p.w > -reach * p.truncate().length())).then_some(off)
        };
        let mut some: Vec<(usize, usize, usize, Stood)> = Vec::new();
        for (k, p) in all.props.iter().enumerate() {
            let m = &all.models[p.model];
            if m.big && (away || eye.y > p.at.y + m.top) || c.is_some() && all.gate.contains(&k) {
                continue; // a stadium's roof and walls, seen from outside, would hide the track; and a gate moves
            }
            let (sin, cos) = p.turn.sin_cos();
            let mid = p.at + Vec3::new(m.middle.x * cos + m.middle.z * sin, m.middle.y, m.middle.z * cos - m.middle.x * sin);
            if let Some(off) = far(mid, m.reach) {
                // from above, everything is as far away as its pixels are small
                let off = if c.is_some() { off } else { px * 1024.0 };
                let level = m.levels.iter().rposition(|l| l.0 <= off).unwrap_or(0);
                if !m.levels.is_empty() {
                    some.push((all.shown(p.pic, time), p.model, level, Stood { at: p.at.into(), turn: p.turn, size: [1.0; 2], tint: [255; 4] }));
                }
            }
        }
        let turn = (-ahead.x).atan2(-ahead.z);
        for (b, face) in all.boards.iter().zip(&s.shows).filter(|_| c.is_some()) {
            if far(b.at + Vec3::Y * b.high / 2.0, b.wide.hypot(b.high) / 2.0).is_some() {
                some.push((all.shown(*face, time), 0, 0, Stood { at: b.at.into(), turn, size: [b.wide, b.high], tint: b.tint }));
            }
        }
        if some.is_empty() {
            return (None, vec![]);
        }
        // within a batch the furthest first, so that leaves mix with what is behind them and not with the sky
        let deep = |p: &Stood| (Vec3::from(p.at) - eye).dot(ahead);
        some.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)).then(deep(&b.3).total_cmp(&deep(&a.3))));
        let mut batches: Vec<(usize, Range<u32>, Range<u32>)> = Vec::new();
        for (i, group) in some.chunk_by(|a, b| (a.0, a.1, a.2) == (b.0, b.1, b.2)).scan(0, |at, g| { *at += g.len(); Some((*at - g.len(), g)) }) {
            batches.push((group[0].0, all.models[group[0].1].levels[group[0].2].1.clone(), i as u32..(i + group.len()) as u32));
        }
        let stood: Vec<Stood> = some.iter().map(|p| p.3).collect();
        (Some(self.buffer(&stood, BufferUsages::VERTEX)), batches)
    }

    /// A picture of what a camera sees, without what a window has over it.
    pub fn snap(&self, s: &Scene, c: Option<&Camera>, show: &Show, w: u32, h: u32) -> Res<image::RgbImage> {
        let t = self.gpu.texture(w, h, 1, 1, self.format, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC);
        let mut e = self.begin();
        self.draw(&mut e, s, c, c.is_some(), show, &t.create_view(&Default::default()), &self.target(w, h));
        self.read(e, &t)
    }

    /// Finishes these orders and brings back the picture they made.
    pub fn read(&self, mut e: CommandEncoder, t: &Texture) -> Res<image::RgbImage> {
        let (w, h) = (t.width(), t.height());
        let row = (w * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let out = self.gpu.device.create_buffer(&BufferDescriptor { label: None, size: (row * h) as u64, usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false });
        e.copy_texture_to_buffer(t.as_image_copy(), TexelCopyBufferInfo { buffer: &out, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, t.size());
        let sent = self.gpu.queue.submit([e.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        out.slice(..).map_async(MapMode::Read, move |r| drop(tx.send(r)));
        self.gpu.device.poll(Maintain::WaitForSubmissionIndex(sent));
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let blue = matches!(t.format(), TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb);
        let px = out.slice(..).get_mapped_range().chunks(row as usize).flat_map(|l| l[..w as usize * 4].chunks_exact(4))
            .flat_map(|p| if blue { [p[2], p[1], p[0]] } else { [p[0], p[1], p[2]] }).collect();
        image::RgbImage::from_raw(w, h, px).ok_or("the picture came out the wrong size".into())
    }
}

pub struct Target {
    deep: TextureView,
    many: Option<TextureView>,
    pub w: u32,
    pub h: u32,
}

fn pass<'a>(e: &'a mut CommandEncoder, to: &TextureView, load: LoadOp<Color>) -> RenderPass<'a> {
    e.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment { view: to, resolve_target: None, ops: Operations { load, store: StoreOp::Store } })],
        ..Default::default()
    })
}

/// Where some pixels lie in a smaller copy, and how many there are, with one to spare on either side.
fn span(from: u32, to: u32, level: u32, size: u32) -> (u32, u32) {
    let most = (size >> level).max(1);
    let a = (from >> level).saturating_sub(1).min(most - 1);
    (a, ((to >> level) + 2).min(most).max(a + 1) - a)
}

/// The average of the four numbers that one of a smaller copy stands for.
fn quarter(last: &[f32], side: usize, i: usize, j: usize) -> f32 {
    let at = |i: usize, j: usize| last[(i.min(side - 1)) * side + j.min(side - 1)];
    (at(2 * i, 2 * j) + at(2 * i + 1, 2 * j) + at(2 * i, 2 * j + 1) + at(2 * i + 1, 2 * j + 1)) / 4.0
}

/// A number from 0 to 1 in half precision.
fn half(v: f32) -> u16 {
    if v < 6.2e-5 {
        return (v * 16777216.0) as u16;
    }
    let b = v.to_bits() + 0x1000;
    (((b >> 23) - 112) << 10 | (b >> 13 & 0x3ff)) as u16
}

/// Where the ground is painted finest for a camera: a little ahead of it.
pub fn ahead_of(c: &Camera) -> DVec2 {
    let a = c.axes().0;
    let flat = DVec3::new(a.x, 0.0, a.z).normalize_or_zero() * 60.0;
    DVec2::new(c.eye.x + flat.x, c.eye.z + flat.z)
}

#[cfg(test)]
#[path = "tests/gpu.rs"]
mod tests;
