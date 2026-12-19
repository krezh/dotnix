//! Waves of colored light drifting across a scene that may span several screens, each of which
//! draws its own part.

#![forbid(unsafe_code)]

use bytemuck::must_cast_slice;

use super::{
    backdrop::{SCENE, bind, fill, pipeline, uniform},
    drift::Drift,
    renderer::Gpu,
};
use crate::{
    math::color,
    theme::{BLUE, GREEN, LAVENDER, MAUVE, PEACH, PINK, SAPPHIRE, TEAL, TEXT},
};

/// What the light goes through from one side of the scene to the other, ending as it starts.
const COLORS: [u32; 9] = [
    MAUVE, BLUE, SAPPHIRE, TEAL, GREEN, LAVENDER, PINK, PEACH, MAUVE,
];
pub const LAYERS: usize = 3;
/// How many numbers the shader is told.
const NUMBERS: usize = 4 * (5 + COLORS.len() + 4 * LAYERS);

const WAVES: &str = r"
struct Layer {
    // How far down it lies, how far its light reaches up, where it is among the colors and how
    // strong it is.
    lies: vec4<f32>,
    // Three waves make its crest: how fast each turns from pixel to pixel, how far along it is and
    // how high it goes.
    turns: vec4<f32>,
    along: vec4<f32>,
    heights: vec4<f32>,
}
struct Waves {
    // Where this screen is in the scene, then how big that is, in pixels.
    scene: vec4<f32>,
    // How soft the light is, how much of it there is and how far it reaches down.
    look: vec4<f32>,
    drift: Drift,
    text: vec4<f32>,
    colors: array<vec4<f32>, 9>,
    layers: array<Layer, 3>,
}
@group(0) @binding(0) var<uniform> waves: Waves;

// How bright it is so far below its crest.
fn light(below: f32, up: f32) -> f32 {
    if (below < 0.0) {
        let near = max(1.0 + below / up, 0.0);
        return near * near * (3.0 - 2.0 * near) * 0.8;
    }
    let near = max(1.0 - below / waves.look.z, 0.0);
    return near * near * 0.6;
}

fn softened(below: f32, up: f32) -> f32 {
    let soft = waves.look.x;
    if (soft < 0.5) {
        return light(below, up);
    }
    var sum = 0.0;
    var total = 0.0;
    for (var i = -6; i <= 6; i++) {
        let off = f32(i) * 0.4;
        let weight = exp(-0.5 * off * off);
        sum += weight * light(below + off * soft, up);
        total += weight;
    }
    return sum / total;
}

// Where a pixel of the screen is seen in the scene.
fn seen_at(spot: vec2<f32>) -> vec2<f32> {
    let size = waves.scene.zw;
    let lies = spot + waves.scene.xy;
    return lies + drifted(lies / size.y, waves.drift) * vec2<f32>(0.0833, 0.0509) * size.y;
}

// How far down a layer's crest is there, and how steep.
fn crest_at(x: f32, layer: Layer) -> vec2<f32> {
    let turned = x * layer.turns.xyz + layer.along.xyz;
    let slope = dot(cos(turned) * layer.turns.xyz, layer.heights.xyz);
    return vec2<f32>(layer.lies.x + dot(sin(turned), layer.heights.xyz), slope);
}

fn away_from(y: f32, crest: vec2<f32>) -> f32 {
    return abs(y - crest.x) / sqrt(1.0 + crest.y * crest.y);
}

// All of it at a pixel of the screen, premultiplied.
fn waves_at(spot: vec2<f32>) -> vec4<f32> {
    let size = waves.scene.zw;
    let at = seen_at(spot);
    let line = clamp(1.0 - waves.look.x / 8.0, 0.0, 1.0);
    var color = vec4<f32>(0.0);
    for (var i = 0; i < 3; i++) {
        let layer = waves.layers[i];
        let crest = crest_at(at.x, layer);
        let below = at.y - crest.x;
        let hue = fract(at.x / size.x * 0.75 + layer.lies.z + clamp(crest.x / size.y, 0.0, 1.0) * 0.4);
        let place = hue * 8.0;
        let nearest = min(i32(place), 7);
        let shade = mix(waves.colors[nearest].rgb, waves.colors[nearest + 1].rgb, place - f32(nearest));
        let shown = clamp(softened(below, layer.lies.y) * layer.lies.w, 0.0, 1.0);
        color = vec4<f32>(shade, 1.0) * shown + color * (1.0 - shown);
        let edge = clamp(1.0 - away_from(at.y, crest), 0.0, 1.0) * 0.85 * layer.lies.w * line;
        color = vec4<f32>(mix(shade, waves.text.rgb, 0.45), 1.0) * edge + color * (1.0 - edge);
    }
    return color * waves.look.y;
}
";

const LIT: &str = r"
@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let color = waves_at(position.xy);
    let noise = grain(position.xy) / 255.0 * min(color.a * 8.0, 1.0);
    return clamp(color + vec4<f32>(vec3<f32>(noise), 0.0), vec4<f32>(0.0), vec4<f32>(color.aaa, 1.0));
}
";

/// What a picture showing the waves would be without them, and without what is written over them.
const CLEARED: &str = r"
@group(0) @binding(1) var picture: texture_2d<f32>;
// Where something is written: the left, the top, the right and the bottom, in pixels.
@group(0) @binding(2) var<uniform> written: array<vec4<f32>, 2>;

fn under(spot: vec2<f32>) -> vec3<f32> {
    let last = vec2<f32>(textureDimensions(picture)) - 0.5;
    let inside = clamp(spot, vec2<f32>(0.5), last);
    let color = waves_at(inside);
    let seen = textureLoad(picture, vec2<i32>(inside), 0).rgb;
    let left = (seen - color.rgb) / max(1.0 - color.a, 0.02);
    return clamp(left, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn cleared(spot: vec2<f32>) -> vec3<f32> {
    // When the picture was made is only known to a frame, so right at a crest, where the light
    // breaks off, it is filled in from either side.
    let near = waves.scene.w / 360.0;
    let at = seen_at(spot);
    var away = near;
    for (var i = 0; i < 3; i++) {
        away = min(away, away_from(at.y, crest_at(at.x, waves.layers[i])));
    }
    if (away < near) {
        let off = vec2<f32>(0.0, near * 2.0);
        return 0.5 * (under(spot - off) + under(spot + off));
    }
    return under(spot);
}

@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let spot = position.xy;
    for (var i = 0; i < 2; i++) {
        let box = written[i];
        if (all(spot > box.xy) && all(spot < box.zw)) {
            // From what is around it, the nearest side the most.
            let near = 1.0 / vec4<f32>(spot - box.xy, box.zw - spot);
            let sum = near.x * cleared(vec2<f32>(box.x, spot.y))
                + near.y * cleared(vec2<f32>(spot.x, box.y))
                + near.z * cleared(vec2<f32>(box.z, spot.y))
                + near.w * cleared(vec2<f32>(spot.x, box.w));
            return vec4<f32>(sum / dot(near, vec4<f32>(1.0)), 1.0);
        }
    }
    return vec4<f32>(cleared(spot), 1.0);
}
";

/// One curtain of light, in pixels of the scene; its crest is the sum of three sines.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layer {
    pub y: f32,
    pub reach: f32,
    /// Where it is among the colors, in turns.
    pub hue: f32,
    pub strength: f32,
    /// Radians from one pixel to the next.
    pub turns: [f32; 3],
    /// Radians at the scene's left.
    pub along: [f32; 3],
    pub heights: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WavesLook {
    /// Where the screen is in the scene, then the scene's size, in the screen's pixels.
    pub scene: [f32; 4],
    pub layers: [Layer; LAYERS],
    /// How far the light reaches below a crest, in pixels.
    pub down: f32,
    /// As a Gaussian of so many pixels.
    pub soft: f32,
    pub shown: f32,
    pub drift: Drift,
}

impl WavesLook {
    /// The same on a picture so many times smaller.
    pub(super) fn smaller(&self, times: f32) -> Self {
        let down = |length: f32| length / times;
        Self {
            scene: self.scene.map(down),
            layers: self.layers.map(|layer| Layer {
                y: down(layer.y),
                reach: down(layer.reach),
                turns: layer.turns.map(|turn| turn * times),
                heights: layer.heights.map(down),
                ..layer
            }),
            down: down(self.down),
            soft: down(self.soft),
            ..*self
        }
    }

    fn uniform(&self) -> Vec<f32> {
        let mut uniform = self.scene.to_vec();
        uniform.extend([self.soft, self.shown, self.down, 0.0]);
        uniform.extend(self.drift.uniform());
        uniform.extend(color(TEXT));
        uniform.extend(COLORS.into_iter().flat_map(color));
        for layer in &self.layers {
            uniform.extend([layer.y, layer.reach, layer.hue, layer.strength]);
            for three in [layer.turns, layer.along, layer.heights] {
                uniform.extend(three);
                uniform.push(0.0);
            }
        }
        uniform
    }
}

/// Draws no more than once in anything handed to the graphics card, as all of it shares one uniform.
pub struct Waves {
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Waves {
    pub fn new(gpu: &Gpu) -> Self {
        Self::onto(gpu, gpu.format())
    }

    /// For drawing onto something in `format`.
    pub(super) fn onto(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let device = gpu.device();
        let pipeline = pipeline(device, "waves", &format!("{WAVES}{LIT}"), format, true);
        let uniform = uniform(device, NUMBERS);
        Self {
            queue: gpu.queue.clone(),
            group: bind(device, &pipeline, [uniform.as_entire_binding()]),
            pipeline,
            uniform,
        }
    }

    /// Records them over what `target` shows, or over nothing but `ground`, premultiplied.
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        ground: Option<[f32; 4]>,
        look: &WavesLook,
    ) {
        self.queue
            .write_buffer(&self.uniform, 0, must_cast_slice(&look.uniform()));
        let load = ground.map_or(wgpu::LoadOp::Load, |ground| {
            let [r, g, b, a] = ground.map(f64::from);
            wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a })
        });
        fill(encoder, &self.pipeline, target, load, &self.group);
    }
}

/// Takes the waves out of pictures of them, so others can go on over what was behind them.
pub struct Clearing {
    pipeline: wgpu::RenderPipeline,
}

impl Clearing {
    pub fn new(gpu: &Gpu) -> Self {
        let source = format!("{WAVES}{CLEARED}");
        Self {
            pipeline: pipeline(gpu.device(), "cleared waves", &source, SCENE, false),
        }
    }

    /// `picture` without the waves, which were as `look` has them in it, and without what was
    /// written over them, each from its left and top to its right and bottom in pixels.
    pub fn clear(
        &self,
        gpu: &Gpu,
        picture: &wgpu::TextureView,
        look: &WavesLook,
        written: [[f32; 4]; 2],
    ) -> wgpu::TextureView {
        let device = gpu.device();
        let cleared = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("cleared waves"),
                size: picture.texture().size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SCENE,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let told = uniform(device, NUMBERS);
        gpu.queue
            .write_buffer(&told, 0, must_cast_slice(&look.uniform()));
        let boxes = uniform(device, 8);
        gpu.queue.write_buffer(&boxes, 0, must_cast_slice(&written));
        let resources = [
            told.as_entire_binding(),
            wgpu::BindingResource::TextureView(picture),
            boxes.as_entire_binding(),
        ];
        let group = bind(device, &self.pipeline, resources);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let load = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        fill(&mut encoder, &self.pipeline, &cleared, load, &group);
        gpu.queue.submit([encoder.finish()]);
        cleared
    }
}

#[cfg(test)]
#[path = "waves_test.rs"]
mod tests;
