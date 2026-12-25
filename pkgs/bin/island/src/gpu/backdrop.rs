//! What a full-screen view lies on: pictures of the whole screen giving way to each other, the
//! windows going away over them, and one sheet of glass blurring both, which may flow behind it.

#![forbid(unsafe_code)]

use bytemuck::must_cast_slice;
use wgpu::util::{BufferInitDescriptor, DeviceExt};

use super::{
    drift::{DRIFT, Drift},
    export::DeviceTexture,
    renderer::Gpu,
    waves::{Waves, WavesLook},
};
use crate::share::Image;

/// The scene is blurred this many times smaller.
const SMALLER: u32 = 4;
/// Windows told apart from what is behind them; past this they go with it.
pub const MOST_WINDOWS: usize = 32;
/// Shapes the glass is joined by, such as droplets beside it.
pub const MOST_DROPS: usize = crate::merge::MAX_DROPS;

/// How many numbers the glass is told.
const NUMBERS: usize = 4 * (8 + MOST_DROPS);

pub(super) const FULL: &str = r"
@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn grain(at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(at, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
}
";

/// One picture of the screen over those before it, as much of it as has come.
const PAPER: &str = r"
// How it comes, its front and its back along the way, then the screen's size in pixels, then where
// from as shares of the screen or which way.
struct Reveal { how: vec4<f32>, size: vec4<f32> }
@group(0) @binding(0) var paper: texture_2d<f32>;
@group(0) @binding(1) var soft: sampler;
@group(0) @binding(2) var<uniform> reveal: Reveal;

fn between(low: f32, high: f32, at: f32) -> f32 {
    return clamp((at - low) / max(high - low, 0.0001), 0.0, 1.0);
}

@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = reveal.size.xy;
    let at = position.xy / size;
    let color = textureSampleLevel(paper, soft, at, 0.0).rgb;
    let front = reveal.how.y;
    let back = reveal.how.z;
    let kind = reveal.how.x;
    var shown = 1.0;
    if (kind > 3.5) {
        let way = reveal.size.zw;
        let reach = length(size);
        let spot = position.xy - size * 0.5;
        var along = dot(spot, way) / reach + 0.5;
        if (kind > 4.5) {
            along = along + sin(dot(spot, vec2<f32>(way.y, -way.x)) / 20.0) * 20.0 / reach;
        }
        shown = 1.0 - between(back, front + 0.0005, along);
    } else if (kind > 1.5) {
        let middle = reveal.size.zw * size;
        let reach = length(max(middle, size - middle));
        let out = length(position.xy - middle);
        if (kind > 2.5) {
            shown = between(reach * (1.0 - front), reach * (1.0 - back) + 0.5, out);
        } else {
            shown = 1.0 - between(reach * back, reach * front + 0.5, out);
        }
    } else if (kind > 0.5) {
        shown = front;
    }
    return vec4<f32>(color * shown, shown);
}
";

/// The windows as they were, going away from where they were.
const WINDOWS: &str = r"
// How much of them is left, their size now, how many there are and how far round each belongs to it.
struct Windows { how: vec4<f32>, size: vec4<f32>, rects: array<vec4<f32>, 32> }
@group(0) @binding(0) var shot: texture_2d<f32>;
@group(0) @binding(1) var soft: sampler;
@group(0) @binding(2) var<uniform> windows: Windows;

@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = windows.size.xy;
    let at = (position.xy / size - 0.5) / windows.how.y + 0.5;
    if (any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0))) {
        return vec4<f32>(0.0);
    }
    let spot = at * size;
    var part = 0.0;
    for (var i = 0; i < i32(windows.how.z); i++) {
        let rect = windows.rects[i];
        let past = max(max(rect.xy - spot, spot - rect.xy - rect.zw), vec2<f32>(0.0));
        part = max(part, 1.0 - smoothstep(windows.how.w * 0.25, windows.how.w, length(past)));
    }
    let shown = part * windows.how.x;
    return vec4<f32>(textureSampleLevel(shot, soft, at, 0.0).rgb * shown, shown);
}
";

const SHRINK: &str = r"
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var soft: sampler;

@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = 1.0 / vec2<f32>(textureDimensions(scene));
    let at = position.xy * 4.0;
    var sum = vec3<f32>(0.0);
    for (var y = -1.0; y < 2.0; y += 2.0) {
        for (var x = -1.0; x < 2.0; x += 2.0) {
            sum += textureSampleLevel(scene, soft, (at + vec2<f32>(x, y)) * pixel, 0.0).rgb;
        }
    }
    return vec4<f32>(sum * 0.25, 1.0);
}
";

/// One way of a Gaussian, each tap reading two pixels at once.
const BLUR: &str = r"
// Which way, then how softly, in pixels.
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var soft: sampler;
@group(0) @binding(2) var<uniform> blur: vec4<f32>;

@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = 1.0 / vec2<f32>(textureDimensions(scene));
    let at = position.xy * pixel;
    var sum = textureSampleLevel(scene, soft, at, 0.0).rgb;
    let sigma = blur.z;
    if (sigma < 0.05) {
        return vec4<f32>(sum, 1.0);
    }
    var total = 1.0;
    let reach = min(i32(ceil(sigma * 3.0)), 96);
    for (var i = 1; i <= reach; i += 2) {
        let near = exp(-0.5 * pow(f32(i) / sigma, 2.0));
        let far = exp(-0.5 * pow(f32(i + 1) / sigma, 2.0));
        let weight = near + far;
        let step = blur.xy * pixel * (f32(i) + far / weight);
        sum += weight * textureSampleLevel(scene, soft, at + step, 0.0).rgb;
        sum += weight * textureSampleLevel(scene, soft, at - step, 0.0).rgb;
        total += 2.0 * weight;
    }
    return vec4<f32>(sum / total, 1.0);
}
";

/// The scene, the glass over it and its edge, and the screen as it was while that gives way.
const GLASS: &str = r"
struct Glass {
    body: vec4<f32>,
    drops: array<vec4<f32>, 6>,
    // Its corners' radius, how round they are, how strong its tint is and how much of it there is.
    look: vec4<f32>,
    // How much of its edge is its own rather than the bar's, the bar's width, how many pixels make
    // one, and how much of the screen as it was is left.
    edge: vec4<f32>,
    // Its color, then how strong the bar's shadow is.
    tint: vec4<f32>,
    border: vec4<f32>,
    // Whether only the glass is drawn, over what is really there; whether it is the splash's on
    // black, how much of what is behind it has come then, and how many pixels make one of its layout.
    alone: vec4<f32>,
    drift: Drift,
}
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var blurred: texture_2d<f32>;
@group(0) @binding(2) var shot: texture_2d<f32>;
@group(0) @binding(3) var light: texture_2d<f32>;
@group(0) @binding(4) var soft: sampler;
@group(0) @binding(5) var<uniform> glass: Glass;

fn corner_distance(at: vec2<f32>, rect: vec4<f32>, radius: f32, power: f32) -> f32 {
    let extent = rect.zw * 0.5;
    let r = min(radius, min(extent.x, extent.y));
    let q = abs(at - rect.xy - extent) - extent + r;
    let out = max(q, vec2<f32>(0.0));
    return pow(pow(out.x, power) + pow(out.y, power), 1.0 / power) + min(max(q.x, q.y), 0.0) - r;
}

// To the edge of the glass, the droplets beside it included.
fn edge_distance(at: vec2<f32>) -> f32 {
    let radius = glass.look.x;
    let power = glass.look.y;
    var d = corner_distance(at, glass.body, radius, power);
    for (var i = 0; i < 6; i++) {
        if (glass.drops[i].z > 0.5) {
            d = min(d, corner_distance(at, glass.drops[i], radius, power));
        }
    }
    return d;
}

fn saturated(color: vec3<f32>, by: f32) -> vec3<f32> {
    return mix(vec3<f32>(dot(color, vec3<f32>(0.213, 0.715, 0.072))), color, by);
}

fn over(color: vec3<f32>, light: vec4<f32>) -> vec3<f32> {
    return light.rgb + color * (1.0 - light.a);
}

// What the glass shows of what is behind it.
fn sheet(spot: vec2<f32>, at: vec2<f32>) -> vec3<f32> {
    // Drawn in a little, so bending it never reaches past the edge of the picture.
    let pulled = 0.5 + (at - 0.5) * (1.0 - 0.17 * glass.drift.first.x);
    let bent = pulled + 0.07 * drifted(spot / f32(textureDimensions(scene).y), glass.drift);
    let seen = saturated(textureSampleLevel(blurred, soft, bent, 0.0).rgb, 1.35);
    var behind = clamp(seen, vec3<f32>(0.0), vec3<f32>(1.0));
    behind += textureSampleLevel(light, soft, at, 0.0).rgb * (1.0 - behind);
    return mix(behind, glass.tint.rgb, glass.look.z);
}

// The splash's glass on black. `island-plymouth/frames.py` draws it the same.
fn splash(spot: vec2<f32>) -> vec3<f32> {
    let unit = glass.alone.w;
    let color = vec3<f32>(0.17, 0.17, 0.25);
    let d = edge_distance(spot) / unit;
    let step = 0.75 * unit;
    let lean = vec2<f32>(
        edge_distance(spot + vec2<f32>(step, 0.0)) - edge_distance(spot - vec2<f32>(step, 0.0)),
        edge_distance(spot + vec2<f32>(0.0, step)) - edge_distance(spot - vec2<f32>(0.0, step)),
    ) / (2.0 * step);
    let bend = clamp(1.0 + d / 26.0, 0.0, 1.0);
    let facing = normalize(vec3<f32>(lean * bend, sqrt(max(1.0 - bend * bend, 0.0)) + 0.02));
    let shine = 0.3 * pow(max(dot(facing, normalize(vec3<f32>(-0.35, -0.62, 0.7))), 0.0), 46.0);
    let under = 0.105 * pow(max(dot(facing, normalize(vec3<f32>(0.3, 0.8, 0.45))), 0.0), 5.0);
    let rim = (1.0 - smoothstep(0.0, 1.6, abs(d + 0.9))) * (0.216 + 0.5 * max(-lean.y, 0.0));
    let body = 0.92 * (0.72 + 0.28 * facing.z - 0.22 * lean.y * bend);
    let lit = color * (body + 0.126 * bend * bend * bend + under)
        + 0.85 * shine
        + mix(vec3<f32>(0.8, 0.84, 0.96), color, 0.35) * rim
        + vec3<f32>(0.067, 0.067, 0.106) * 0.02;
    let inside = clamp(0.5 - d * unit, 0.0, 1.0);
    let halo = 0.06 * exp(-max(d, 0.0) / 34.0) * (1.0 - inside);
    return lit * inside + color * halo;
}

@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let spot = position.xy;
    let at = spot / vec2<f32>(textureDimensions(scene));
    if (glass.alone.y > 0.0) {
        // Inside its rim, which stays as it is.
        let within = clamp(0.5 - edge_distance(spot) - 1.8 * glass.alone.w, 0.0, 1.0);
        let color = mix(splash(spot), sheet(spot, at), within * glass.alone.z);
        return vec4<f32>(color + grain(spot) / 255.0, 1.0);
    }
    var there = 1.0 - glass.alone.x;
    var color = textureSampleLevel(scene, soft, at, 0.0).rgb * there;
    let d = edge_distance(spot);
    let present = glass.look.w;
    let darkness = glass.tint.w * present * (1.0 - glass.edge.x);
    if (darkness > 0.0 && d > 0.0) {
        let pixels = glass.edge.z;
        let fall = edge_distance(spot - vec2<f32>(0.0, 10.0 * pixels)) / (15.0 * pixels);
        let shade = 0.35 / (1.0 + exp(1.7 * fall)) + 0.3 * clamp(1.5 - abs(d - 0.5), 0.0, 1.0);
        let dark = darkness * shade * clamp(d + 0.5, 0.0, 1.0);
        color *= 1.0 - dark;
        there = mix(there, 1.0, dark);
    }
    let inside = clamp(0.5 - d, 0.0, 1.0) * present;
    if (inside > 0.0) {
        color = mix(color, sheet(spot, at), inside);
        there = mix(there, 1.0, inside);
    }
    let own = glass.edge.x;
    let pixel = glass.edge.z;
    let line = glass.edge.y * pixel * 0.5;
    if (line > 0.0) {
        let bar = clamp(0.5 + line - abs(d + line), 0.0, 1.0) * (1.0 - own) * present;
        color = over(color, glass.border * bar);
        there = mix(there, 1.0, glass.border.a * bar);
    }
    let along = clamp((spot.y - glass.body.y) / max(glass.body.w, 1.0), 0.0, 1.0);
    let cool = vec3<f32>(0.8039, 0.8392, 0.9569);
    let top = vec4<f32>(0.6);
    let middle = vec4<f32>(cool * 0.26, 0.26);
    let foot = vec4<f32>(cool * 0.16, 0.16);
    let edge = select(
        mix(middle, foot, (along - 0.35) / 0.65),
        mix(top, middle, along / 0.35),
        along < 0.35,
    );
    let lit = edge * clamp(0.5 + 0.75 * pixel - abs(d), 0.0, 1.0) * own * present;
    color = over(color, lit);
    there = mix(there, 1.0, lit.a);
    if (glass.edge.w > 0.0) {
        color = mix(color, textureSampleLevel(shot, soft, at, 0.0).rgb, glass.edge.w);
    }
    return vec4<f32>(color + grain(spot) / 255.0 * there, there);
}
";

/// How a picture of the screen comes over the one before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coming {
    /// All of it at once.
    Whole,
    Fade,
    /// Out from a place given as shares of the screen.
    Grow([f32; 2]),
    /// In to a place from the edges.
    Outer([f32; 2]),
    /// Across, the way given.
    Along([f32; 2]),
    /// Across with a waving front.
    Wave([f32; 2]),
}

/// How far a picture has come: where its front is along its way, and where it is whole behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
    pub coming: Coming,
    pub front: f32,
    pub back: f32,
}

impl Reveal {
    pub const WHOLE: Self = Self {
        coming: Coming::Whole,
        front: 1.0,
        back: 1.0,
    };

    fn uniform(&self, [w, h]: [u32; 2]) -> [f32; 8] {
        let (kind, [x, y]) = match self.coming {
            Coming::Whole => (0.0, [0.0; 2]),
            Coming::Fade => (1.0, [0.0; 2]),
            Coming::Grow(from) => (2.0, from),
            Coming::Outer(to) => (3.0, to),
            Coming::Along(way) => (4.0, way),
            Coming::Wave(way) => (5.0, way),
        };
        [kind, self.front, self.back, 0.0, w as f32, h as f32, x, y]
    }
}

/// The sheet of glass, in pixels from the screen's top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub body: [f32; 4],
    pub drops: Vec<[f32; 4]>,
    pub corner: (f32, f32),
    pub tint: f32,
    pub color: [f32; 3],
    /// How much of it there is.
    pub present: f32,
    /// How softly it blurs what is behind it.
    pub blur: f32,
    /// How much its edge is its own rather than the bar's.
    pub own: f32,
    /// The bar's edge: how wide, and its color, premultiplied.
    pub border: (f32, [f32; 4]),
    /// How strong the bar's shadow is.
    pub shadow: f32,
    /// It is the splash's glass, on black.
    pub splash: Option<Splash>,
}

/// The dark square the boot splash leaves, as it pours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splash {
    /// How much of what is behind the glass has come into it.
    pub behind: f32,
    /// How many pixels make one of its layout.
    pub unit: f32,
}

/// What one frame shows.
pub struct Scene<'a> {
    /// The pictures of the screen, the lowest first, and how far each has come.
    pub papers: &'a [(wgpu::TextureView, Reveal)],
    /// Where the windows were, in pixels.
    pub windows: &'a [[f32; 4]],
    /// How far the windows have gone.
    pub away: f32,
    pub sheet: Sheet,
    /// The light in what is behind the glass, which flows as it does.
    pub flow: Option<WavesLook>,
    /// How much of the screen as it was still lies over it all.
    pub before: f32,
    /// Only the glass is drawn, over what is really there.
    pub alone: bool,
    pub scale: f32,
}

impl Scene<'_> {
    /// What the glass is told.
    fn uniform(&self) -> Vec<f32> {
        let sheet = &self.sheet;
        let mut uniform = sheet.body.to_vec();
        uniform.extend(sheet.drops.iter().take(MOST_DROPS).flatten());
        uniform.resize(4 + 4 * MOST_DROPS, 0.0);
        let (border, line) = sheet.border;
        uniform.extend([sheet.corner.0, sheet.corner.1, sheet.tint, sheet.present]);
        uniform.extend([sheet.own, border, self.scale, self.before]);
        uniform.extend(sheet.color);
        uniform.push(sheet.shadow);
        uniform.extend(line);
        let alone = f32::from(u8::from(self.alone));
        uniform.extend(match sheet.splash {
            Some(splash) => [alone, 1.0, splash.behind, splash.unit],
            None => [alone, 0.0, 0.0, 0.0],
        });
        let drift = self.flow.map_or_else(Drift::default, |flow| flow.drift);
        uniform.extend(drift.uniform());
        uniform
    }
}

/// What the blur was last made from; it is made again only once this changes.
#[derive(PartialEq)]
struct Made {
    papers: Vec<(wgpu::TextureView, Reveal)>,
    count: usize,
    away: f32,
    blur: f32,
}

/// One screen's room to draw in.
pub struct Canvas {
    size: [u32; 2],
    scene: wgpu::TextureView,
    small: [wgpu::TextureView; 2],
    light: wgpu::TextureView,
    shot: Option<wgpu::TextureView>,
    nothing: wgpu::TextureView,
    made: Option<Made>,
    /// What the glass is drawn from, and whether that flows.
    glass: Option<(bool, wgpu::BindGroup)>,
}

pub struct Backdrop {
    device: wgpu::Device,
    queue: wgpu::Queue,
    export_device_id: u64,
    paper: wgpu::RenderPipeline,
    windows: wgpu::RenderPipeline,
    shrink: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    waves: Waves,
    /// What the glass is told. Every frame is handed over before the next is drawn.
    told: wgpu::Buffer,
    soft: wgpu::Sampler,
}

pub(super) const SCENE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Finer than the screen, so a wide blur of a dark picture has no steps in it.
const SMALL: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(super) fn pipeline(
    device: &wgpu::Device,
    name: &str,
    source: &str,
    format: wgpu::TextureFormat,
    blended: bool,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(name),
        source: wgpu::ShaderSource::Wgsl(format!("{FULL}{DRIFT}{source}").into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(name),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: blended.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Room for so many `numbers` a shader is told, which may change from frame to frame.
pub(super) fn uniform(device: &wgpu::Device, numbers: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (numbers * size_of::<f32>()) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// What `pipeline` draws from, in the order of its bindings.
pub(super) fn bind<'a>(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    resources: impl IntoIterator<Item = wgpu::BindingResource<'a>>,
) -> wgpu::BindGroup {
    let entries: Vec<wgpu::BindGroupEntry<'_>> = (0..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    })
}

/// Draws all over `target`.
pub(super) fn fill(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}

impl Backdrop {
    pub fn new(gpu: &Gpu) -> Self {
        let device = gpu.device().clone();
        let soft = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::MirrorRepeat,
            address_mode_v: wgpu::AddressMode::MirrorRepeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        Self {
            paper: pipeline(&device, "paper", PAPER, SCENE, true),
            windows: pipeline(&device, "windows", WINDOWS, SCENE, true),
            shrink: pipeline(&device, "shrink", SHRINK, SMALL, false),
            blur: pipeline(&device, "blur", BLUR, SMALL, false),
            glass: pipeline(&device, "glass", GLASS, gpu.format(), false),
            waves: Waves::onto(gpu, SMALL),
            told: uniform(&device, NUMBERS),
            queue: gpu.queue.clone(),
            export_device_id: gpu.export_device_id(),
            device,
            soft,
        }
    }

    fn texture(
        &self,
        [width, height]: [u32; 2],
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        })
    }

    /// `pixels` on the graphics card, blue first or red first.
    pub fn picture(&self, size: [u32; 2], pixels: &[u8], blue_first: bool) -> wgpu::TextureView {
        let format = if blue_first {
            wgpu::TextureFormat::Bgra8Unorm
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let texture = self.texture(size, format, wgpu::TextureUsages::COPY_DST);
        self.queue.write_texture(
            texture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size[0] * 4),
                rows_per_image: Some(size[1]),
            },
            wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
        );
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// An image shared with the compositor, if it is one island's own device made.
    pub fn shared(&self, image: &Image) -> Option<wgpu::TextureView> {
        let frame = image.downcast_ref::<DeviceTexture>()?;
        if !frame.same_device(self.export_device_id) {
            return None;
        }
        Some(
            frame
                .texture()
                .create_view(&wgpu::TextureViewDescriptor::default()),
        )
    }

    /// Room for a screen `size` pixels big that looked like `shot`.
    pub fn canvas(&self, size: [u32; 2], shot: Option<wgpu::TextureView>) -> Canvas {
        let drawn = |size, format| {
            self.texture(size, format, wgpu::TextureUsages::RENDER_ATTACHMENT)
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let small = size.map(|side| side.div_ceil(SMALLER));
        Canvas {
            size,
            scene: drawn(size, SCENE),
            small: [drawn(small, SMALL), drawn(small, SMALL)],
            light: drawn(small, SMALL),
            shot,
            nothing: self.picture([1, 1], &[0, 0, 0, 255], false),
            made: None,
            glass: None,
        }
    }

    fn bound(
        &self,
        pipeline: &wgpu::RenderPipeline,
        textures: &[&wgpu::TextureView],
        uniform: Option<&wgpu::Buffer>,
    ) -> wgpu::BindGroup {
        let textures = textures.iter().copied();
        let resources = textures
            .map(wgpu::BindingResource::TextureView)
            .chain([wgpu::BindingResource::Sampler(&self.soft)])
            .chain(uniform.map(wgpu::Buffer::as_entire_binding));
        bind(&self.device, pipeline, resources)
    }

    fn pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        target: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
        textures: &[&wgpu::TextureView],
        uniform: Option<&[f32]>,
    ) {
        let uniform = uniform.map(|values| {
            self.device.create_buffer_init(&BufferInitDescriptor {
                label: None,
                contents: must_cast_slice(values),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        });
        let group = self.bound(pipeline, textures, uniform.as_ref());
        fill(encoder, pipeline, target, load, &group);
    }

    /// Makes what is behind the glass, and that blurred.
    fn make(&self, encoder: &mut wgpu::CommandEncoder, canvas: &Canvas, scene: &Scene<'_>) {
        let size = canvas.size;
        let mut load = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        for (paper, reveal) in scene.papers {
            let uniform = reveal.uniform(size);
            self.pass(
                encoder,
                &self.paper,
                &canvas.scene,
                load,
                &[paper],
                Some(&uniform),
            );
            load = wgpu::LoadOp::Load;
        }
        if let Some(shot) = canvas.shot.as_ref().filter(|_| scene.away < 1.0) {
            let count = scene.windows.len().min(MOST_WINDOWS);
            let mut uniform = vec![
                1.0 - scene.away,
                1.0 - 0.05 * scene.away,
                count as f32,
                14.0 * scene.scale,
                size[0] as f32,
                size[1] as f32,
                0.0,
                0.0,
            ];
            uniform.extend(scene.windows[..count].iter().flatten());
            uniform.resize(8 + 4 * MOST_WINDOWS, 0.0);
            self.pass(
                encoder,
                &self.windows,
                &canvas.scene,
                load,
                &[shot],
                Some(&uniform),
            );
        }
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        let [first, second] = &canvas.small;
        self.pass(encoder, &self.shrink, first, clear, &[&canvas.scene], None);
        let sigma = scene.sheet.blur / SMALLER as f32;
        for (from, to, way) in [(first, second, [1.0, 0.0]), (second, first, [0.0, 1.0])] {
            let uniform = [way[0], way[1], sigma, 0.0];
            self.pass(encoder, &self.blur, to, clear, &[from], Some(&uniform));
        }
    }

    /// Records `scene` into `target`, which is as big as `canvas`.
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        canvas: &mut Canvas,
        scene: &Scene<'_>,
    ) {
        let wanted = Made {
            papers: scene.papers.to_vec(),
            count: scene.windows.len(),
            away: scene.away,
            blur: scene.sheet.blur,
        };
        if canvas.made.as_ref() != Some(&wanted) {
            self.make(encoder, canvas, scene);
            canvas.made = Some(wanted);
        }
        if let Some(flow) = &scene.flow {
            let look = flow.smaller(SMALLER as f32);
            self.waves
                .draw(encoder, &canvas.light, Some([0.0; 4]), &look);
        }
        self.queue
            .write_buffer(&self.told, 0, must_cast_slice(&scene.uniform()));
        let flows = scene.flow.is_some();
        canvas.glass.take_if(|(flowed, _)| *flowed != flows);
        let (_, group) = canvas.glass.get_or_insert_with(|| {
            let textures = [
                &canvas.scene,
                &canvas.small[0],
                canvas.shot.as_ref().unwrap_or(&canvas.nothing),
                if flows {
                    &canvas.light
                } else {
                    &canvas.nothing
                },
            ];
            (flows, self.bound(&self.glass, &textures, Some(&self.told)))
        });
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        fill(encoder, &self.glass, target, clear, group);
    }
}

#[cfg(test)]
#[path = "backdrop_test.rs"]
mod tests;
