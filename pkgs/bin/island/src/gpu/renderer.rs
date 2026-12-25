//! Draws lists of sprites with wgpu: every shape, picture and glyph is one instance of one pipeline.

use std::{
    cell::RefCell,
    panic::{self, AssertUnwindSafe},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use super::{
    damage::{Damage, covered},
    export::DeviceTexture,
};
use crate::{
    merge::{Join, MAX_DROPS, MAX_PIECES, Merge, Piece, Split},
    share::Image,
};

use ash::ext;
use bytemuck::{NoUninit, must_cast_slice};
use tracing::{error, info, warn};
use wgpu::hal::api::Vulkan;

#[path = "window.rs"]
mod window;
pub(crate) use window::{LockNative, Window};

/// The atlas's side when the device opens; it grows once, to [`MOST_ATLAS`], before it is ever
/// emptied to make room.
const FIRST_ATLAS: u32 = 2048;
pub const MOST_ATLAS: u32 = 4096;
static ATLAS_SIDE: AtomicU32 = AtomicU32::new(FIRST_ATLAS);

/// How many pixels the atlas is across and down, now.
pub fn atlas_side() -> u32 {
    ATLAS_SIDE.load(Ordering::Relaxed)
}

fn atlas(device: &wgpu::Device, side: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let atlas = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        texture_binding_view_dimension: None,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
    (atlas, view)
}

fn bind_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    screen: &wgpu::Buffer,
    atlas_view: &wgpu::TextureView,
    (sampler, smooth): (&wgpu::Sampler, &wgpu::Sampler),
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: screen.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(smooth),
            },
        ],
    })
}
const FIRST_ROOM: usize = 8192;

const SHADER: &str = r#"
// `chain` holds the droplets splitting off the bar, two to each: left, width, waist and thread,
// then where it parts, the edge it is cut at and whether it is. Its last row is the drop of glass
// below a widget: its middle, radius and how softly it blends, with none at radius 0. `pieces`
// holds the `rest.x` pieces of glass standing on their own, two to each: left, top, width and
// height, then radius, blend and how it joins.
struct Screen { size: vec2<f32>, pad: vec2<f32>, shift: vec2<f32>, rest: vec2<f32>, chain: array<vec4<f32>, 13>, pieces: array<vec4<f32>, 32> }
const GAMMA_1_8 = vec4<f32>(0.14805, -0.89459, 1.47591, -0.32467);

@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var nearest: sampler;
@group(0) @binding(3) var blended: sampler;

struct In {
    @builtin(vertex_index) index: u32,
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) params: vec4<f32>,
    @location(4) clip: vec4<f32>,
    @location(5) edges: vec4<f32>,
    @location(6) near_cover: vec4<f32>,
    @location(7) far_cover: vec4<f32>,
    @location(8) covered: vec4<f32>,
}
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) texel: vec2<f32>,
    @location(2) @interpolate(flat) rect: vec4<f32>,
    @location(3) @interpolate(flat) uv: vec4<f32>,
    @location(4) @interpolate(flat) color: vec4<f32>,
    @location(5) @interpolate(flat) params: vec4<f32>,
    @location(6) @interpolate(flat) clip: vec4<f32>,
    @location(7) @interpolate(flat) edges: vec4<f32>,
    @location(8) @interpolate(flat) near_cover: vec4<f32>,
    @location(9) @interpolate(flat) far_cover: vec4<f32>,
    @location(10) @interpolate(flat) covered: vec4<f32>,
}

// An image between two places, which may lie between pixels.
fn is_gliding(kind: f32) -> bool {
    return kind > 1.125 && kind < 1.5;
}

// The bar, the menu hanging from it and the droplets splitting off it, drawn as one surface.
fn is_merged(kind: f32) -> bool {
    return kind > 9.5 && kind < 14.5;
}

@vertex fn vs(v: In) -> Out {
    let at = vec2<f32>(f32(v.index & 1u), f32(v.index >> 1u));
    var rect = v.rect;
    if (v.params.y > 0.5 && v.params.y < 1.125 && v.params.w == 0.0) {
        let pixel = screen.pad.x;
        rect = vec4<f32>(ceil(v.rect.xy * pixel - 0.5) / pixel, v.rect.zw);
    }
    var quad = rect;
    let glides = is_gliding(v.params.y);
    if (glides) {
        let one = 1.0 / screen.pad.x;
        quad = vec4<f32>(rect.xy - one, rect.zw + 2.0 * one);
    }
    if (is_merged(v.params.y)) {
        var reach = v.clip.y + 2.0;
        if (v.params.y > 12.5 && v.params.y < 13.5) {
            reach = reach + 3.0 * v.clip.z + v.clip.w;
        }
        var low = min(rect.xy, v.uv.xy) - reach;
        var high = max(rect.xy + rect.zw, v.uv.xy + v.uv.zw) + reach;
        for (var i = 0; i < 6; i++) {
            let drop = screen.chain[2 * i];
            if (drop.y > 0.5) {
                low.x = min(low.x, drop.x - reach);
                high.x = max(high.x, drop.x + drop.y + reach);
            }
        }
        let drip = screen.chain[12];
        if (drip.z > 0.01) {
            low = min(low, drip.xy - drip.z - reach);
            high = max(high, drip.xy + drip.z + reach);
        }
        for (var i = 0; i < i32(screen.rest.x); i++) {
            let piece = screen.pieces[2 * i];
            low = min(low, piece.xy - reach);
            high = max(high, piece.xy + piece.zw + reach);
        }
        quad = vec4<f32>(low, high - low);
    }
    var pos = quad.xy + at * quad.zw;
    let share = select(at, (pos - rect.xy) / max(rect.zw, vec2<f32>(0.0001)), glides);
    if (v.params.w != 0.0 && !is_merged(v.params.y)) {
        let middle = v.rect.xy + v.rect.zw * 0.5;
        let arm = pos - middle;
        let s = sin(v.params.w);
        let c = cos(v.params.w);
        pos = middle + vec2<f32>(arm.x * c - arm.y * s, arm.x * s + arm.y * c);
    }
    var out: Out;
    let shown = pos + screen.shift;
    out.position = vec4<f32>(shown.x / screen.size.x * 2.0 - 1.0, 1.0 - shown.y / screen.size.y * 2.0, 0.0, 1.0);
    out.local = pos;
    out.texel = v.uv.xy + share * v.uv.zw;
    out.rect = rect;
    out.uv = v.uv;
    out.color = v.color;
    out.params = v.params;
    out.clip = v.clip;
    out.edges = v.edges;
    out.near_cover = v.near_cover;
    out.far_cover = v.far_cover;
    out.covered = v.covered;
    return out;
}

fn corner_distance(local: vec2<f32>, center: vec2<f32>, half_size: vec2<f32>, radius: f32, power: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(local - center) - half_size + r;
    let out = max(q, vec2<f32>(0.0));
    let bend = pow(pow(out.x, power) + pow(out.y, power), 1.0 / power);
    return bend + min(max(q.x, q.y), 0.0) - r;
}

fn smooth_min(a: f32, b: f32, blend: f32) -> f32 {
    if (blend <= 0.0) {
        return min(a, b);
    }
    let h = max(blend - abs(a - b), 0.0) / blend;
    return min(a, b) - h * h * blend * 0.25;
}

fn smooth_max(a: f32, b: f32, blend: f32) -> f32 {
    return -smooth_min(-a, -b, blend);
}

const DROP_HALF: f32 = 19.0;
const WAIST_RADIUS: f32 = 30.0;
const WAIST_BLEND: f32 = 7.0;
const THREAD_BLEND: f32 = 6.0;

// As `merge::with_chain`: `bar` with the droplets in `screen.chain` added, their waists cut in
// and their threads joined on.
fn with_chain(at: vec2<f32>, bar: f32, body: vec4<f32>, radius: f32, power: f32) -> f32 {
    let middle = body.y + DROP_HALF;
    let centre = body.x + body.z * 0.5;
    var d = bar;
    for (var i = 0; i < 6; i++) {
        let drop = screen.chain[2 * i];
        let part = screen.chain[2 * i + 1];
        if (drop.y < 0.5) {
            continue;
        }
        var shape = corner_distance(at, vec2<f32>(drop.x + drop.y * 0.5, middle), vec2<f32>(drop.y * 0.5, DROP_HALF), radius, power);
        if (part.z > 0.5) {
            let left = drop.x + drop.y * 0.5 < centre;
            shape = max(shape, select(part.y - at.x, at.x - part.y, left));
        }
        d = min(d, shape);
    }
    for (var i = 0; i < 6; i++) {
        let drop = screen.chain[2 * i];
        let edge = screen.chain[2 * i + 1].x;
        if (drop.y < 0.5 || drop.z <= 0.05) {
            continue;
        }
        let r = WAIST_RADIUS;
        let up = length(at - vec2<f32>(edge, middle - DROP_HALF - r + drop.z)) - r;
        let down = length(at - vec2<f32>(edge, middle + DROP_HALF + r - drop.z)) - r;
        d = smooth_max(d, -min(up, down), WAIST_BLEND);
    }
    for (var i = 0; i < 6; i++) {
        let drop = screen.chain[2 * i];
        let edge = screen.chain[2 * i + 1].x;
        if (drop.y < 0.5 || drop.w <= 0.2) {
            continue;
        }
        let left = drop.x + drop.y * 0.5 < centre;
        let near = select(drop.x, drop.x + drop.y, left);
        let gap = abs(edge - near);
        if (gap > 0.05) {
            let thread = corner_distance(at, vec2<f32>((edge + near) * 0.5, middle), vec2<f32>(gap * 0.5 + drop.w + 2.0, drop.w), drop.w, 2.0);
            d = smooth_min(d, thread, THREAD_BLEND);
        }
    }
    return d;
}

// The drop of glass in `screen.chain`'s last row blended into `d`, while there is one.
fn with_drip(at: vec2<f32>, d: f32) -> f32 {
    let drip = screen.chain[12];
    if (drip.z <= 0.01) {
        return d;
    }
    return smooth_min(d, length(at - drip.xy) - drip.z, drip.w);
}

// How softly a film blends at its ends, of its middle.
const FILM_SIDES: f32 = 0.45;

// `bar` with the pieces of glass standing on their own added.
fn with_pieces(at: vec2<f32>, bar: f32, power: f32) -> f32 {
    var d = bar;
    var before = bar;
    for (var i = 0; i < i32(screen.rest.x); i++) {
        let rect = screen.pieces[2 * i];
        let how = screen.pieces[2 * i + 1];
        let half = rect.zw * 0.5;
        let own = corner_distance(at, rect.xy + half, half, how.x, power);
        if (how.z > 2.5) {
            d = smooth_min(d, own, how.y);
            continue;
        }
        var blend = how.y;
        if (how.z > 0.5 && how.z < 1.5) {
            let out = min(abs(at.x - rect.x - half.x) / half.x, 1.0);
            blend = blend * (1.0 - (1.0 - FILM_SIDES) * out);
        }
        d = min(d, smooth_min(before, own, blend));
        if (how.z < 1.5) {
            before = own;
        }
    }
    return d;
}

// As `merge::distance` and `merge::with_chain`: the bar `body`, unless it is
// away, the menu `hang` from it, the droplets splitting off it, a drop below it and the pieces of
// glass standing on their own as one blended surface.
fn merged(at: vec2<f32>, body: vec4<f32>, radius: f32, power: f32, hang: vec4<f32>, rounding: f32, blend: f32) -> f32 {
    if (body.z < 1.0 || body.w < 1.0) {
        return with_pieces(at, 1.0e6, power);
    }
    return with_pieces(at, with_bar(at, body, radius, power, hang, rounding, blend), power);
}

fn with_bar(at: vec2<f32>, body: vec4<f32>, radius: f32, power: f32, hang: vec4<f32>, rounding: f32, blend: f32) -> f32 {
    let bar = corner_distance(at, body.xy + body.zw * 0.5, body.zw * 0.5, radius, power);
    if (hang.w < 0.5 || hang.z < 1.0) {
        return with_drip(at, with_chain(at, bar, body, radius, power));
    }
    let top = body.y + body.w * 0.5;
    let extent = vec2<f32>(hang.z * 0.5, (hang.y + hang.w - top) * 0.5);
    let menu = corner_distance(at, vec2<f32>(hang.x + extent.x, top + extent.y), extent, rounding, 2.0);
    if (at.y < top) {
        return with_drip(at, with_chain(at, min(bar, menu), body, radius, power));
    }
    return with_drip(at, with_chain(at, smooth_min(bar, menu, min(blend, 2.0 * hang.w)), body, radius, power));
}

// How much of a line `width` wide (1 when 0) just inside an edge `d` away covers.
fn inside_line(d: f32, width: f32, pixel: f32) -> f32 {
    let half = select(0.5, width * 0.5, width > 0.0);
    return clamp(0.5 + (half - abs(d + half)) * pixel, 0.0, 1.0);
}

fn ink(coverage: f32, color: vec4<f32>) -> f32 {
    let shade = color.rgb / max(color.a, 0.0001);
    let brightness = dot(shade, vec3<f32>(0.30, 0.59, 0.11));
    let contrast = saturate(4.0 * (0.75 - brightness));
    let a = coverage * (contrast + 1.0) / (coverage * contrast + 1.0);
    let correction = (GAMMA_1_8.x * brightness + GAMMA_1_8.y) * a + (GAMMA_1_8.z * brightness + GAMMA_1_8.w);
    return a + a * (1.0 - a) * correction;
}

// How far in from a scrolling area's edge what passes under it fades out.
const EDGE_DEPTH: f32 = 44.0;

// How far the light under the pointer reaches, as a share of the glass's longer side, and how
// much of that it takes to fade to the glass's own tint.
const GLASS_REACH: f32 = 0.9;
const GLASS_FALL: f32 = 0.75;
const GLASS_SHINE: f32 = 0.10;

// How strong the glass's tint is round its light, where it has faded, and its rim: under the
// pointer, and over what is chosen.
const POINTER_GLASS: vec3<f32> = vec3<f32>(0.26, 0.10, 0.30);
const CHOSEN_GLASS: vec3<f32> = vec3<f32>(0.20, 0.09, 0.22);
// A card's glass: its tint at the top, at the bottom, and its rim.
const CARD_GLASS: vec3<f32> = vec3<f32>(0.075, 0.02, 0.09);
// A control's glass at rest, and its shine; a list grown out of one eases to the second, `uv.z`.
const RAISED_GLASS: vec3<f32> = vec3<f32>(0.06, 0.02, 0.11);
const SHEET_GLASS: vec3<f32> = vec3<f32>(0.13, 0.06, 0.13);
const RAISED_SHINE: f32 = 0.16;
// A control at rest lit in its own colour, and its shine.
const LIT_GLASS: vec3<f32> = vec3<f32>(0.20, 0.10, 0.34);
const LIT_SHINE: f32 = 0.18;

// Lit glass, `color` premultiplied by how far it has come in: a tint brightest round the light
// `uv.xy` from its top left, a line just inside its edge and a shine along its top, all stronger
// as the press `uv.z` goes to 1. With `uv.w` at 1 it is what is chosen rather than the pointer;
// at 2 it is a card, its tint fading from top to bottom, and at 3 a control at rest, likewise.
fn glass(v: Out, center: vec2<f32>, radius: f32, power: f32, pixel: f32) -> vec4<f32> {
    let shown = v.color.a;
    if (shown <= 0.0) {
        return vec4<f32>(0.0);
    }
    let tint = v.color.rgb / shown;
    let card = v.uv.w > 1.5;
    let press = select(v.uv.z, 0.0, card);
    let d = corner_distance(v.local, center, v.rect.zw * 0.5, radius, power);
    let inside = clamp(0.5 - d * pixel, 0.0, 1.0);
    let reach = max(v.rect.z, v.rect.w) * GLASS_REACH * GLASS_FALL;
    let fall = select(
        clamp(length(v.local - v.rect.xy - v.uv.xy) / reach, 0.0, 1.0),
        clamp((v.local.y - v.rect.y) / max(v.rect.w, 1.0), 0.0, 1.0),
        card,
    );
    let raised_glass = v.uv.w > 2.5;
    let lit_glass = v.uv.w > 3.5;
    let strength = select(
        select(
            select(mix(POINTER_GLASS, CHOSEN_GLASS, v.uv.w), CARD_GLASS, card),
            mix(RAISED_GLASS, SHEET_GLASS, v.uv.z),
            raised_glass,
        ),
        LIT_GLASS,
        lit_glass,
    );
    let lit = mix(strength.x + 0.12 * press, strength.y + 0.05 * press, fall) * inside;
    let raised = corner_distance(v.local - vec2<f32>(0.0, 1.0), center, v.rect.zw * 0.5, radius, power);
    let shine = select(select(GLASS_SHINE, RAISED_SHINE, raised_glass), LIT_SHINE, lit_glass) * inside * clamp(0.5 + raised * pixel, 0.0, 1.0);
    let rim = (strength.z + 0.20 * press) * inside_line(d, 1.0, pixel);
    let body = vec4<f32>(shine) + vec4<f32>(tint * lit, lit) * (1.0 - shine);
    return (vec4<f32>(tint * rim, rim) + body * (1.0 - rim)) * shown;
}

// As `ui::PANEL_RADIUS`, the corners of what lies over a sprite.
const COVER_RADIUS: f32 = 16.0;

// How much shows at `at` past `cover`, which hides `by` of what is under it.
fn past_cover(at: vec2<f32>, cover: vec4<f32>, by: f32) -> f32 {
    if (by <= 0.0) {
        return 1.0;
    }
    let half = cover.zw * 0.5;
    let d = corner_distance(at, cover.xy + half, half, COVER_RADIUS, 2.0);
    return 1.0 - by * clamp(0.5 - d * screen.pad.x, 0.0, 1.0);
}

@fragment fn fs(v: Out) -> @location(0) vec4<f32> {
    if (is_merged(v.params.y)) {
        return shade(v);
    }
    let top = v.edges.y * clamp(1.0 - (v.local.y - v.edges.x) / EDGE_DEPTH, 0.0, 1.0);
    let bottom = v.edges.w * clamp(1.0 - (v.edges.z - v.local.y) / EDGE_DEPTH, 0.0, 1.0);
    let shown = past_cover(v.local, v.near_cover, v.covered.x) * past_cover(v.local, v.far_cover, v.covered.y);
    return shade(v) * (1.0 - top) * (1.0 - bottom) * shown;
}

// A mask drawn at another size than it was made at. Nothing past its own part of the atlas counts.
fn coverage(at: vec2<f32>, part: vec4<f32>) -> f32 {
    if (any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0))) {
        return 0.0;
    }
    return textureSampleLevel(atlas, blended, part.xy + at * part.zw, 0.0).a;
}

// That mask blurred as a Gaussian of `sigma`, its rect reaching three of them past it.
fn flown(v: Out, sigma: f32) -> f32 {
    let origin = v.rect.xy + 3.0 * sigma;
    let size = max(v.rect.zw - 6.0 * sigma, vec2<f32>(0.0001));
    if (sigma < 0.02) {
        return coverage((v.local - origin) / size, v.uv);
    }
    var sum = 0.0;
    var total = 0.0;
    for (var y = -6; y <= 6; y++) {
        for (var x = -6; x <= 6; x++) {
            let step = vec2<f32>(f32(x), f32(y)) * 0.45;
            let weight = exp(-0.5 * dot(step, step));
            sum = sum + weight * coverage((v.local + step * sigma - origin) / size, v.uv);
            total = total + weight;
        }
    }
    return sum / total;
}

// Light running round an edge: nothing for the first 45%, then blue, white and mauve.
fn sweep(turn: f32) -> vec4<f32> {
    let blue = vec4<f32>(0.5373, 0.7059, 0.9804, 1.0);
    let mauve = vec4<f32>(0.7961, 0.6510, 0.9686, 1.0);
    let white = vec4<f32>(1.0);
    var light = blue * clamp((turn - 0.45) / 0.25, 0.0, 1.0);
    light = mix(light, white, clamp((turn - 0.70) / 0.12, 0.0, 1.0));
    light = mix(light, mauve, clamp((turn - 0.82) / 0.08, 0.0, 1.0));
    return light * (1.0 - clamp((turn - 0.90) / 0.10, 0.0, 1.0));
}

fn soft_erf(t: vec2<f32>) -> vec2<f32> {
    let c = clamp(t, vec2<f32>(-4.0), vec2<f32>(4.0));
    return tanh(1.1283792 * c + 0.1009 * c * c * c);
}

fn shade(v: Out) -> vec4<f32> {
    if (!is_merged(v.params.y) && (v.local.x < v.clip.x || v.local.y < v.clip.y || v.local.x > v.clip.z || v.local.y > v.clip.w)) {
        discard;
    }
    let center = v.rect.xy + v.rect.zw * 0.5;
    let radius = v.params.x;
    let kind = v.params.y;
    let power = v.params.z;
    let pixel = screen.pad.x;
    if (kind < 0.5) {
        var fade = 1.0 - v.uv.x * clamp((v.local.y - v.rect.y) / max(v.rect.w, 1.0), 0.0, 1.0);
        if (v.uv.y > 0.0) {
            let t = clamp(min(v.local.x - v.uv.z, v.uv.w - v.local.x) / v.uv.y, 0.0, 1.0);
            fade = fade * t * t * (3.0 - 2.0 * t);
        }
        return v.color * fade *clamp(0.5 - corner_distance(v.local, center, v.rect.zw * 0.5, radius, power) * pixel, 0.0, 1.0);
    } else if (kind < 1.5) {
        var sampled = vec4<f32>(0.0);
        if (is_gliding(kind)) {
            // Nothing past its own part of the atlas counts.
            let size = vec2<f32>(textureDimensions(atlas));
            let low = v.uv.xy * size;
            let high = low + v.uv.zw * size;
            let at = v.texel * size;
            let held = clamp(at - low + 0.5, vec2<f32>(0.0), vec2<f32>(1.0))
                * clamp(high - at + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
            let within = clamp(at, low + 0.5, high - 0.5) / size;
            sampled = textureSampleLevel(atlas, blended, within, 0.0) * held.x * held.y;
        } else {
            sampled = textureSampleLevel(atlas, nearest, v.texel, 0.0);
        }
        if (power < 0.5) {
            return v.color * ink(sampled.a, v.color);
        }
        if (radius > 0.0) {
            return sampled * v.color * clamp(0.5 - corner_distance(v.local, center, v.rect.zw * 0.5, radius, power) * pixel, 0.0, 1.0);
        }
        return sampled * v.color;
    } else if (kind < 2.5) {
        if (v.uv.z > 2.5) {
            let half = v.rect.zw * 0.5;
            let inside = clamp(0.5 - corner_distance(v.local, center, half, radius, power) * pixel, 0.0, 1.0);
            let moved = corner_distance(v.local - vec2<f32>(0.0, v.uv.y), center, half, radius, power);
            let t = clamp(moved / (v.uv.x * 1.41421356), -4.0, 4.0);
            let spread = tanh(1.1283792 * t + 0.1009 * t * t * t);
            return v.color * (0.5 + 0.5 * spread) * inside;
        }
        if (v.uv.z > 1.5) {
            let sigma = v.uv.x;
            let shape_half = v.rect.zw * 0.5 - 3.0 * sigma;
            let p = v.local - center;
            let s = sigma * 1.41421356;
            let across = soft_erf((p + shape_half) / s) - soft_erf((p - shape_half) / s);
            let held = (v.clip.zw - v.clip.xy) * 0.5;
            let within = clamp(0.5 - corner_distance(v.local, v.clip.xy + held, held, radius, power) * pixel, 0.0, 1.0);
            return v.color * 0.25 * across.x * across.y * within;
        }
        if (v.uv.z > 0.5) {
            let sigma = v.uv.x;
            let shape_half = v.rect.zw * 0.5 - 3.0 * sigma;
            let d = corner_distance(v.local, center, shape_half, radius, power);
            let t = clamp(d / (sigma * 1.41421356), -4.0, 4.0);
            let spread = tanh(1.1283792 * t + 0.1009 * t * t * t);
            let body = corner_distance(v.local, center - vec2<f32>(0.0, v.uv.y), shape_half, radius, power);
            return v.color * (0.5 - 0.5 * spread) * clamp(0.5 + body * pixel, 0.0, 1.0);
        }
        let blur = v.uv.x;
        let half_size = v.rect.zw * 0.5 - blur;
        let d = corner_distance(v.local, center, half_size, radius, power);
        let body = corner_distance(v.local, center - vec2<f32>(0.0, v.uv.y), half_size, radius, power);
        return v.color * (1.0 - smoothstep(-blur, blur, d)) * clamp(0.5 + body, 0.0, 1.0);
    }
    if (kind < 3.5) {
        let d = corner_distance(v.local, center, v.rect.zw * 0.5, radius, power);
        let fade = 1.0 - v.uv.y * clamp((v.local.y - v.rect.y) / max(v.rect.w, 1.0), 0.0, 1.0);
        return v.color * fade * inside_line(d, v.uv.x, pixel);
    }
    if (kind < 4.5) {
        let a = v.rect.xy + v.uv.xy;
        let ab = v.rect.xy + v.uv.zw - a;
        let t = clamp(dot(v.local - a, ab) / max(dot(ab, ab), 0.0001), 0.0, 1.0);
        return v.color * clamp(0.5 + (radius - length(v.local - a - ab * t)) * pixel, 0.0, 1.0);
    }
    if (kind > 16.5) {
        let d = corner_distance(v.local, center, v.rect.zw * 0.5, radius, power);
        let spoke = v.local - center;
        let turn = fract(atan2(spoke.x, -spoke.y) / 6.2831853 - v.uv.y);
        return sweep(turn) * v.color.a * inside_line(d, v.uv.x, pixel);
    }
    if (kind > 15.5) {
        return v.color * ink(flown(v, radius), v.color);
    }
    if (kind > 14.5) {
        return glass(v, center, radius, power, pixel);
    }
    if (kind > 9.5) {
        let d = merged(v.local, v.rect, radius, power, v.uv, v.clip.x, v.clip.y);
        if (kind < 10.5) {
            return v.color * clamp(0.5 - d * pixel, 0.0, 1.0);
        }
        if (kind < 11.5) {
            return v.color * inside_line(d, v.clip.z, pixel);
        }
        if (kind < 12.5) {
            return v.color * clamp(0.5 + (0.5 - abs(d - 0.5)) * pixel, 0.0, 1.0);
        }
        if (kind > 13.5) {
            let reach = max(v.rect.w, v.uv.y + v.uv.w - v.rect.y);
            let along = clamp((v.local - v.rect.xy) / vec2<f32>(v.rect.z, reach), vec2<f32>(0.0), vec2<f32>(1.0));
            let light = textureSampleLevel(atlas, blended, v.color.xy + along * v.color.zw, 0.0);
            return light * v.params.w * clamp(0.5 - d * pixel, 0.0, 1.0);
        }
        let sigma = v.clip.z;
        let thrown = merged(v.local - vec2<f32>(0.0, v.clip.w), v.rect, radius, power, v.uv, v.clip.x, v.clip.y);
        let t = clamp(thrown / (sigma * 1.41421356), -4.0, 4.0);
        let spread = tanh(1.1283792 * t + 0.1009 * t * t * t);
        return v.color * (0.5 - 0.5 * spread) * clamp(0.5 + d * pixel, 0.0, 1.0);
    }
    if (kind > 8.5) {
        let inside = clamp(0.5 - corner_distance(v.local, center, v.rect.zw * 0.5, radius, power) * pixel, 0.0, 1.0);
        let fall = clamp(1.0 - length((v.local - v.rect.xy - v.uv.xy) / v.uv.zw), 0.0, 1.0);
        return v.color * inside * select(fall * fall, fall, v.uv.x > 0.0);
    }
    if (kind > 7.5) {
        let light = textureSampleLevel(atlas, blended, v.texel, 0.0);
        return light * v.color * clamp(0.5 - corner_distance(v.local, center, v.rect.zw * 0.5, radius, power) * pixel, 0.0, 1.0);
    }
    if (kind > 6.5) {
        let spoke = v.local - center;
        let tau = 6.2831853;
        var turn = atan2(spoke.x, -spoke.y) / tau;
        if (turn < 0.0) {
            turn = turn + 1.0;
        }
        var d = abs(length(spoke) - v.uv.x) - radius;
        if (turn < v.uv.y || turn > v.uv.z) {
            let start = v.uv.x * vec2<f32>(sin(v.uv.y * tau), -cos(v.uv.y * tau));
            let stop = v.uv.x * vec2<f32>(sin(v.uv.z * tau), -cos(v.uv.z * tau));
            d = min(length(spoke - start), length(spoke - stop)) - radius;
        }
        return v.color * clamp(0.5 - d * pixel, 0.0, 1.0);
    }
    if (kind > 5.5) {
        let blur = v.uv.x;
        let d = corner_distance(v.local, center, v.rect.zw * 0.5 - blur, radius, power);
        return v.color * (1.0 - smoothstep(-blur, blur, d));
    }
    let along = clamp((v.local.x - v.rect.x) / max(v.rect.z, 0.0001), 0.0, 1.0);
    let edge = v.rect.y + mix(v.uv.x, v.uv.y, along);
    return v.color * clamp((v.local.y - edge) * pixel + 0.5, 0.0, 1.0);
}
"#;

/// Everywhere, for a sprite nothing cuts off.
/// What became of a frame. Past `Shown`, nothing reached the compositor.
pub enum Presented {
    Shown,
    Skipped,
    /// The surface has to be set up again.
    Outdated,
    /// The surface has to be made again.
    Lost,
}

pub const NO_CLIP: [f32; 4] = [-1.0e6, -1.0e6, 1.0e6, 1.0e6];

/// What a surface shows of the sprites: how big it is, how far they are moved on it, and the
/// droplets splitting off the bar drawn in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub size: [f32; 2],
    /// Whole pixels at the scale drawn at, so what is crisp stays crisp.
    pub shift: [f32; 2],
    pub chain: Chain,
    pub pieces: Pieces,
}

impl View {
    pub fn new(size: [f32; 2]) -> Self {
        Self {
            size,
            shift: [0.0; 2],
            chain: NO_CHAIN,
            pieces: NO_PIECES,
        }
    }
}

/// The pieces of glass standing on their own as the shader takes them, and how many there are: two
/// rows to each, its rect, then its radius, blend and how it joins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pieces {
    pub count: usize,
    pub rows: [[f32; 4]; 2 * MAX_PIECES],
}

pub const NO_PIECES: Pieces = Pieces {
    count: 0,
    rows: [[0.0; 4]; 2 * MAX_PIECES],
};

/// `pieces` as the shader takes them; past [`MAX_PIECES`] are left out.
pub fn pieces_of(pieces: &[Piece]) -> Pieces {
    let mut taken = NO_PIECES;
    for (index, piece) in pieces.iter().take(MAX_PIECES).enumerate() {
        let join = match piece.join {
            Join::Piece => 0.0,
            Join::Film => 1.0,
            Join::Aside => 2.0,
            Join::All => 3.0,
        };
        taken.rows[2 * index] = piece.rect;
        taken.rows[2 * index + 1] = [piece.radius, piece.blend, join, 0.0];
        taken.count = index + 1;
    }
    taken
}

/// The droplets splitting off the bar as the shader takes them: two rows to each, its left edge,
/// width, waist and thread, then where it parts, the edge it is cut at and whether it is. The last
/// row is a drop of glass below a widget: its middle, radius and how softly it blends.
pub type Chain = [[f32; 4]; 2 * MAX_DROPS + 1];

pub const NO_CHAIN: Chain = [[0.0; 4]; 2 * MAX_DROPS + 1];

/// How many rows the shader's `Screen` takes.
const SCREEN_ROWS: usize = 2 + NO_CHAIN.len() + 2 * MAX_PIECES;

/// `chain` as the shader takes it; past [`MAX_DROPS`] are left out.
pub fn chain_of(chain: &[Split]) -> Chain {
    let mut rows = NO_CHAIN;
    for (index, split) in chain.iter().take(MAX_DROPS).enumerate() {
        rows[2 * index] = [split.x, split.width, split.waist, split.thread];
        rows[2 * index + 1] = [
            split.anchor,
            split.cut.unwrap_or(0.0),
            if split.cut.is_some() { 1.0 } else { 0.0 },
            0.0,
        ];
    }
    rows
}

/// Whether `at` is in a rect given as left, top, width and height.
pub fn inside(rect: [f32; 4], (x, y): (f32, f32)) -> bool {
    x >= rect[0] && y >= rect[1] && x < rect[0] + rect[2] && y < rect[1] + rect[3]
}

/// What two clips, each left, top, right and bottom, have in common.
pub fn overlap(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// Up to two cards lying over a sprite, which does not show through them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, NoUninit)]
pub struct Covers {
    /// Left, top, width and height.
    pub rects: [[f32; 4]; 2],
    /// How much of it each hides, from 0 to 1, in the first two.
    pub by: [f32; 4],
}

impl Covers {
    pub const NONE: Self = Self {
        rects: [[0.0; 4]; 2],
        by: [0.0; 4],
    };
}

#[repr(C)]
#[derive(Clone, Copy, NoUninit)]
pub struct Sprite {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    /// Premultiplied.
    pub color: [f32; 4],
    /// Corner radius, kind, corner power and a turn about its middle.
    pub params: [f32; 4],
    /// Left, top, right and bottom.
    pub clip: [f32; 4],
    /// Where it fades out under the edges of what it scrolls in: the top edge and how much, then
    /// the bottom edge and how much, each over the shader's `EDGE_DEPTH`.
    pub edges: [f32; 4],
    pub covers: Covers,
}

const _: () = assert!(size_of::<Sprite>() == 9 * size_of::<[f32; 4]>());

/// For a sprite that fades under no edge.
pub const NO_EDGES: [f32; 4] = [0.0; 4];

/// Frames that may be on their way at once: with two, a frame often waits for the compositor to
/// hand a buffer back and misses its refresh.
const FRAME_LATENCY: u32 = 3;

pub const SHAPE: f32 = 0.0;
pub const IMAGE: f32 = 1.0;
/// An image on its way, drawn between pixels rather than on them.
const GLIDING: f32 = 1.25;
const SHADOW: f32 = 2.0;
pub const RING: f32 = 3.0;
const LINE: f32 = 4.0;
const AREA: f32 = 5.0;
const GLOW: f32 = 6.0;
const ARC: f32 = 7.0;
const SOFT: f32 = 8.0;
/// A shape lit softly from its top left corner, fading to nothing across it.
const WASH: f32 = 9.0;
/// How far across and down a wash reaches, as shares of its shape.
const WASH_REACH: (f32, f32) = (0.8, 1.3);
/// The bar, the menu hanging from it and the droplets splitting off it as one surface: its fill,
/// the line just inside its edge, the line just outside it, its shadow and the light over it.
pub const MERGED_FILL: f32 = 10.0;
pub const MERGED_RIM: f32 = 11.0;
pub const MERGED_OUTLINE: f32 = 12.0;
pub const MERGED_SHADOW: f32 = 13.0;
pub const MERGED_GLOW: f32 = 14.0;
/// Glass lit from under the pointer, the hover.
const GLASS: f32 = 15.0;
/// A mask made at another size than it is drawn at, smoothed and maybe blurred.
const FLOWN: f32 = 16.0;
/// Light running round a shape's edge.
const SWEEP: f32 = 17.0;
/// Glass's `uv.w` for a card, lit evenly from above rather than from a point.
const CARD_GLASS: f32 = 2.0;
/// Glass's `uv.w` for a control at rest, lit as a card is but stronger.
const RAISED_GLASS: f32 = 3.0;
/// Glass's `uv.w` for a control at rest lit in its own colour.
const LIT_GLASS: f32 = 4.0;

impl Sprite {
    pub fn shape(rect: [f32; 4], color: [f32; 4], radius: f32, power: f32) -> Self {
        Self {
            rect,
            uv: [0.0; 4],
            color,
            params: [radius, SHAPE, power, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// This shape's or ring's color fading down it, to `1 - by` of itself at its foot.
    pub fn fading_down(mut self, by: f32) -> Self {
        self.uv[usize::from(self.params[1] == RING)] = by;
        self
    }

    /// This shape fading out smoothly within `depth` of `ends`, the left and right of what it is
    /// part of.
    pub fn fading_across(mut self, ends: (f32, f32), depth: f32) -> Self {
        self.uv[1] = depth;
        self.uv[2] = ends.0;
        self.uv[3] = ends.1;
        self
    }

    pub fn ring(rect: [f32; 4], color: [f32; 4], radius: f32, power: f32) -> Self {
        Self {
            params: [radius, RING, power, 0.0],
            ..Self::shape(rect, color, radius, power)
        }
    }

    pub fn image(rect: [f32; 4], uv: [f32; 4], color: [f32; 4]) -> Self {
        Self {
            rect,
            uv,
            color,
            params: [0.0, IMAGE, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// A glyph's or a symbol's coverage in `color`, thickened for how light that is.
    pub fn mask(rect: [f32; 4], uv: [f32; 4], color: [f32; 4]) -> Self {
        Self {
            params: [0.0, IMAGE, 0.0, 0.0],
            ..Self::image(rect, uv, color)
        }
    }

    /// `rect` is the shadow's whole reach, `blur` past the shape, which it stays out from under
    /// after dropping `drop`.
    pub fn shadow(rect: [f32; 4], color: [f32; 4], radius: f32, blur: f32, drop: f32) -> Self {
        Self {
            rect,
            uv: [blur, drop, 0.0, 0.0],
            color,
            params: [radius, SHADOW, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// The shadow of `shape`, blurred as a Gaussian of `sigma`, `drop` below it and never under it.
    pub fn drop_shadow(
        [x, y, w, h]: [f32; 4],
        color: [f32; 4],
        radius: f32,
        sigma: f32,
        drop: f32,
    ) -> Self {
        let reach = 3.0 * sigma;
        Self {
            rect: [
                x - reach,
                y + drop - reach,
                w + 2.0 * reach,
                h + 2.0 * reach,
            ],
            uv: [sigma, drop, 1.0, 0.0],
            color,
            params: [radius, SHADOW, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// Drawn over `shape` instead, a drop shadow keeping its reach and drop past it.
    pub fn reshaped(self, shape: [f32; 4]) -> Self {
        if self.params[1] == SHADOW && self.uv[2] == 1.0 {
            Self {
                clip: self.clip,
                edges: self.edges,
                covers: self.covers,
                ..Self::drop_shadow(shape, self.color, self.params[0], self.uv[0], self.uv[1])
            }
        } else {
            Self {
                rect: shape,
                ..self
            }
        }
    }

    /// Raised glass this far grown, from 0 at the control to 1 at the list grown out of it, its
    /// tint easing to the list's.
    pub fn grown(mut self, at: f32) -> Self {
        self.uv[2] = at.clamp(0.0, 1.0);
        self
    }

    /// The shadow cast into `shape` by its own edge, blurred as a Gaussian of `sigma` and falling
    /// `drop` down from its top, so it lies along its top inside edge.
    pub fn inner_shadow(
        shape: [f32; 4],
        color: [f32; 4],
        radius: f32,
        sigma: f32,
        drop: f32,
    ) -> Self {
        Self {
            rect: shape,
            uv: [sigma, drop, 3.0, 0.0],
            color,
            params: [radius, SHADOW, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// `shape`, square cornered, blurred as a Gaussian of `sigma`, under it as well as round it, as
    /// GPUI draws a box shadow. What cuts it off has corners `radius` round.
    pub fn blurred(shape: [f32; 4], color: [f32; 4], radius: f32, sigma: f32) -> Self {
        let mut sprite = Self::drop_shadow(shape, color, radius, sigma, 0.0);
        sprite.uv[2] = 2.0;
        sprite
    }

    /// From `a` to `b`, with round ends.
    pub fn line(a: (f32, f32), b: (f32, f32), width: f32, color: [f32; 4]) -> Self {
        let pad = width / 2.0 + 1.0;
        let (x0, y0) = (a.0.min(b.0) - pad, a.1.min(b.1) - pad);
        let (x1, y1) = (a.0.max(b.0) + pad, a.1.max(b.1) + pad);
        Self {
            rect: [x0, y0, x1 - x0, y1 - y0],
            uv: [a.0 - x0, a.1 - y0, b.0 - x0, b.1 - y0],
            color,
            params: [width / 2.0, LINE, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// Filled from the slope between `a` and `b` down to `bottom`.
    pub fn area(a: (f32, f32), b: (f32, f32), bottom: f32, color: [f32; 4]) -> Self {
        let top = a.1.min(b.1) - 1.0;
        Self {
            rect: [a.0, top, b.0 - a.0, bottom - top],
            uv: [a.1 - top, b.1 - top, 0.0, 0.0],
            color,
            params: [0.0, AREA, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// Light with no edges, `blur` wide, filling `rect`.
    pub fn glow(rect: [f32; 4], color: [f32; 4], radius: f32, blur: f32) -> Self {
        Self {
            rect,
            uv: [blur, 0.0, 0.0, 0.0],
            color,
            params: [radius, GLOW, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// `rect` with `radius` corners, lit from its top left corner and fading out across it.
    pub fn wash(rect: [f32; 4], color: [f32; 4], radius: f32) -> Self {
        Self {
            rect,
            uv: [0.0, 0.0, rect[2] * WASH_REACH.0, rect[3] * WASH_REACH.1],
            color,
            params: [radius, WASH, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// As [`Self::wash`], lit evenly from `at` in from its left and top, `reach` across and down.
    pub fn wash_from(
        rect: [f32; 4],
        color: [f32; 4],
        radius: f32,
        at: (f32, f32),
        reach: (f32, f32),
    ) -> Self {
        Self {
            uv: [at.0, at.1, reach.0, reach.1],
            ..Self::wash(rect, color, radius)
        }
    }

    /// Round `rect`'s middle, `stroke` thick, from the share `from` of the way round from the top,
    /// clockwise, to `to`, with round ends.
    pub fn arc(rect: [f32; 4], stroke: f32, from: f32, to: f32, color: [f32; 4]) -> Self {
        Self {
            rect,
            uv: [rect[2] / 2.0 - stroke / 2.0, from, to, 0.0],
            color,
            params: [stroke / 2.0, ARC, 2.0, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// This shape as lit glass in `color`, premultiplied by how far it has come in, its light
    /// `light` from its top left and pressed by `press`, from 0 to 1, `chosen` as what is chosen
    /// rather than the pointer. What cuts it off stays.
    pub fn glassed(mut self, color: [f32; 4], light: [f32; 2], press: f32, chosen: bool) -> Self {
        self.color = color;
        self.uv = [light[0], light[1], press, f32::from(u8::from(chosen))];
        self.params[1] = GLASS;
        self
    }

    /// This shape as a card's glass in `color`: a tint fading down it, its rim and its shine, or
    /// with `raised`, a control's, stronger.
    pub fn carded(mut self, color: [f32; 4], raised: bool) -> Self {
        self.color = color;
        self.uv = [
            0.0,
            0.0,
            0.0,
            if raised { RAISED_GLASS } else { CARD_GLASS },
        ];
        self.params[1] = GLASS;
        self
    }

    /// This shape as a control's glass at rest, lit in `color`.
    pub fn lit_glass(mut self, color: [f32; 4]) -> Self {
        self.color = color;
        self.uv = [0.0, 0.0, 0.0, LIT_GLASS];
        self.params[1] = GLASS;
        self
    }

    /// Light running round the inside of `rect`'s edge, `width` wide, turned `phase` of the way
    /// round and `strength` strong.
    pub fn sweep(
        rect: [f32; 4],
        (radius, power): (f32, f32),
        width: f32,
        phase: f32,
        strength: f32,
    ) -> Self {
        Self {
            uv: [width, phase, 0.0, 0.0],
            params: [radius, SWEEP, power, 0.0],
            ..Self::shape(rect, [strength; 4], radius, power)
        }
    }

    /// What was made round nothing drawn `by` times the size with its middle of nothing at `to`,
    /// smoothed rather than in whole pixels. A mask can be blurred as a Gaussian of `blur`.
    pub fn flown(mut self, by: f32, to: (f32, f32), blur: f32) -> Self {
        let [x, y, w, h] = self.rect;
        self.rect = [to.0 + x * by, to.1 + y * by, w * by, h * by];
        if self.params[1] != IMAGE {
            return self;
        }
        if self.params[2] < 0.5 {
            let reach = 3.0 * blur;
            let [x, y, w, h] = self.rect;
            self.rect = [x - reach, y - reach, w + 2.0 * reach, h + 2.0 * reach];
            self.params = [blur, FLOWN, 2.0, 0.0];
        } else {
            self.params[0] *= by;
            self.params[1] = SOFT;
        }
        self
    }

    /// `part` of the bar `body`, its corners `corner`, and `merge` hanging from it as one surface.
    /// Nothing cuts it off.
    pub fn merged(
        body: [f32; 4],
        color: [f32; 4],
        (radius, power): (f32, f32),
        merge: &Merge,
        part: f32,
    ) -> Self {
        Self {
            rect: body,
            uv: merge.hang,
            color,
            params: [radius, part, power, 0.0],
            clip: [merge.radius, merge.blend, 0.0, 0.0],
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// The shadow of that surface, as [`Self::drop_shadow`] casts one.
    pub fn merged_shadow(
        body: [f32; 4],
        color: [f32; 4],
        (radius, power): (f32, f32),
        merge: &Merge,
        (sigma, drop): (f32, f32),
    ) -> Self {
        Self {
            rect: body,
            uv: merge.hang,
            color,
            params: [radius, MERGED_SHADOW, power, 0.0],
            clip: [merge.radius, merge.blend, sigma, drop],
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// Light over that surface, `fade` strong: `uv` is a coarse picture of it across the bar, from
    /// the bar's top down to the bar's or the menu's bottom, whichever is lower.
    pub fn merged_glow(
        body: [f32; 4],
        uv: [f32; 4],
        fade: f32,
        (radius, power): (f32, f32),
        merge: &Merge,
    ) -> Self {
        Self {
            rect: body,
            uv: merge.hang,
            color: uv,
            params: [radius, MERGED_GLOW, power, fade],
            clip: [merge.radius, merge.blend, 0.0, 0.0],
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// A coarse picture smoothed up to fill `rect`.
    pub fn soft(rect: [f32; 4], uv: [f32; 4], color: [f32; 4], radius: f32, power: f32) -> Self {
        Self {
            rect,
            uv,
            color,
            params: [radius, SOFT, power, 0.0],
            clip: NO_CLIP,
            edges: NO_EDGES,
            covers: Covers::NONE,
        }
    }

    /// A ring or the merged surface's rim, `width` wide.
    pub fn lined(mut self, width: f32) -> Self {
        if self.params[1] == MERGED_RIM {
            self.clip[2] = width;
        } else {
            self.uv[0] = width;
        }
        self
    }

    pub fn rounded(mut self, radius: f32) -> Self {
        self.params[0] = radius;
        self
    }

    pub fn moved(mut self, x: f32, y: f32) -> Self {
        self.rect[0] += x;
        self.rect[1] += y;
        if self.clip != NO_CLIP {
            self.clip[0] += x;
            self.clip[1] += y;
            self.clip[2] += x;
            self.clip[3] += y;
        }
        if self.edges != NO_EDGES {
            self.edges[0] += y;
            self.edges[2] += y;
        }
        for rect in &mut self.covers.rects {
            rect[0] += x;
            rect[1] += y;
        }
        if self.params[1] == SHAPE && self.uv[1] > 0.0 {
            self.uv[2] += x;
            self.uv[3] += x;
        }
        self
    }

    pub fn is_image(&self) -> bool {
        self.params[1] == IMAGE || self.params[1] == GLIDING
    }

    /// An image drawn between pixels as it moves or grows.
    pub fn gliding(mut self) -> Self {
        if self.params[1] == IMAGE {
            self.params[1] = GLIDING;
        }
        self
    }

    /// Moved to where it rests and `off` from there. An image rests on whole pixels, and glides
    /// between them on its way, so it does not wait and hop as it slows down.
    pub fn glided(self, rest: (f32, f32), off: (f32, f32), scale: f32) -> Self {
        const STILL: f32 = 0.001;
        let mut sprite = self.moved(rest.0, rest.1);
        if off.0.abs() < STILL && off.1.abs() < STILL {
            return sprite;
        }
        if sprite.params[1] == IMAGE && sprite.params[3] == 0.0 {
            let whole = |value: f32| (value * scale - 0.5).ceil() / scale;
            sprite.rect[0] = whole(sprite.rect[0]);
            sprite.rect[1] = whole(sprite.rect[1]);
        }
        sprite.gliding().moved(off.0, off.1)
    }

    /// Fading out under `edges`, unless it already fades under those of something closer in.
    pub fn fading(mut self, edges: [f32; 4]) -> Self {
        if self.edges == NO_EDGES {
            self.edges = edges;
        }
        self
    }

    pub fn faded(mut self, by: f32) -> Self {
        self.color = self.color.map(|channel| channel * by);
        self
    }

    /// Keeps it inside `clip` as well as anything already cutting it off.
    pub fn within(mut self, clip: [f32; 4]) -> Self {
        self.clip = overlap(self.clip, clip);
        self
    }

    /// Hidden where `covers` lie over it.
    pub fn under(mut self, covers: Covers) -> Self {
        self.covers = covers;
        self
    }

    /// Whether any of it lies inside what cuts it off; one cut off whole draws nothing.
    pub fn seen(&self) -> bool {
        let [x, y, w, h] = self.rect;
        let [left, top, right, bottom] = self.clip;
        x < right && y < bottom && x + w > left && y + h > top && left < right && top < bottom
    }

    /// As [`Self::within`], for what may have nothing cutting it off.
    pub fn within_any(self, clip: Option<[f32; 4]>) -> Self {
        clip.map_or(self, |clip| self.within(clip))
    }
}

fn sprite_room(device: &wgpu::Device, sprites: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (sprites * size_of::<Sprite>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

const SCALE_SHADER: &str = r"
struct Scale {
    content: vec4<f32>,
    steps: vec2<f32>,
    opaque: f32,
    unused: f32,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var soft: sampler;
@group(0) @binding(2) var<uniform> scale: Scale;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
};

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Out {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Out;
    out.position = vec4<f32>(corner * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.at = corner;
    return out;
}

@fragment
fn fragment(input: Out) -> @location(0) vec4<f32> {
    let uv = (input.at - scale.content.xy) / scale.content.zw;
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        return vec4<f32>(0.0);
    }
    var sum = vec4<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let offset = (vec2<f32>(f32(x), f32(y)) - vec2<f32>(1.5)) * scale.steps;
            sum += textureSampleLevel(source, soft, uv + offset, 0.0);
        }
    }
    var color = sum / 16.0;
    if scale.opaque > 0.5 {
        color.a = 1.0;
    }
    return color;
}
";

/// Draws a large texture small into a part of the atlas, averaging taps spread over what each
/// pixel stands for, such as a window's capture into its card.
struct Scaler {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Scaler {
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scale"),
            source: wgpu::ShaderSource::Wgsl(SCALE_SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scale"),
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
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        Self {
            layout: pipeline.get_bind_group_layout(0),
            pipeline,
            sampler,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::Texture,
        target: &wgpu::TextureView,
        [x, y, w, h]: [u32; 4],
        content: [f32; 4],
        opaque: bool,
    ) {
        if w == 0 || h == 0 {
            return;
        }
        let tap = |across: f32, shown: f32| 1.0 / (across * shown).max(1.0) / 4.0;
        let uniform = [
            content[0],
            content[1],
            content[2],
            content[3],
            tap(w as f32, content[2]),
            tap(h as f32, content[3]),
            if opaque { 1.0 } else { 0.0 },
            0.0,
        ];
        let scale = wgpu::util::DeviceExt::create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("scale"),
                contents: must_cast_slice(&uniform),
                usage: wgpu::BufferUsages::UNIFORM,
            },
        );
        let view = source.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scale"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: scale.as_entire_binding(),
                },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scale"),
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, w, h);
            pass.draw(0..3, 0..1);
        }
    }
}

/// Records what a frame's sprites go over, into the surface's own picture.
pub type Under<'a> = &'a mut dyn FnMut(&mut wgpu::CommandEncoder, &wgpu::TextureView);

pub struct Gpu {
    screen: wgpu::Buffer,
    size: [f32; 2],
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    pub atlas: wgpu::Texture,
    atlas_view: wgpu::TextureView,
    samplers: (wgpu::Sampler, wgpu::Sampler),
    scaler: Scaler,
    items: RefCell<wgpu::Buffer>,
    format: wgpu::TextureFormat,
    alpha_mode: wgpu::CompositeAlphaMode,
    present_mode: wgpu::PresentMode,
    /// Set once the driver lost the device, such as after a GPU reset.
    lost: Arc<AtomicBool>,
    export_device_id: u64,
}

#[derive(Clone)]
pub(super) struct DeviceQueue {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl DeviceQueue {
    pub(super) fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub(super) fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    fn into_parts(self) -> (wgpu::Device, wgpu::Queue) {
        (self.device, self.queue)
    }
}

fn open_device(
    adapter: &wgpu::Adapter,
    desc: &wgpu::DeviceDescriptor<'_>,
) -> Result<DeviceQueue, wgpu::RequestDeviceError> {
    if !adapter.features().contains(desc.required_features)
        || (desc
            .required_features
            .intersects(wgpu::Features::all_experimental_mask())
            && !desc.experimental_features.is_enabled())
        || !desc.required_limits.check_limits(&adapter.limits())
    {
        return pollster::block_on(adapter.request_device(desc))
            .map(|(device, queue)| DeviceQueue { device, queue });
    }
    // Borrow the HAL adapter without taking ownership of its physical device.
    #[expect(unsafe_code)]
    let hal = unsafe { adapter.as_hal::<Vulkan>() };
    let open = hal.and_then(|hal_adapter| {
        if !hal_adapter
            .physical_device_capabilities()
            .supports_extension(ext::queue_family_foreign::NAME)
        {
            return None;
        }
        // Features and limits were checked above. Only add the supported foreign queue extension.
        #[expect(unsafe_code)]
        unsafe {
            hal_adapter.open_with_callback(
                desc.required_features,
                &desc.required_limits,
                &desc.memory_hints,
                Some(Box::new(|args| {
                    if !args.extensions.contains(&ext::queue_family_foreign::NAME) {
                        args.extensions.push(ext::queue_family_foreign::NAME);
                    }
                })),
            )
        }
        .ok()
    });
    if let Some(hal_device) = open {
        // The same adapter opened this device with exactly the requested features.
        #[expect(unsafe_code)]
        return unsafe { adapter.create_device_from_hal::<Vulkan>(hal_device, desc) }
            .map(|(device, queue)| DeviceQueue { device, queue });
    }
    pollster::block_on(adapter.request_device(desc))
        .map(|(device, queue)| DeviceQueue { device, queue })
}

impl Gpu {
    fn open(
        instance: wgpu::Instance,
        first: &wgpu::Surface<'_>,
        size: [f32; 2],
    ) -> Result<Self, String> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(first),
            ..Default::default()
        }))
        .map_err(|error| format!("no graphics adapter: {error}"))?;
        info!(adapter = adapter.get_info().name, "drawing with wgpu");
        let paired = open_device(
            &adapter,
            &wgpu::DeviceDescriptor {
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            },
        )
        .map_err(|error| format!("cannot open the graphics device: {error}"))?;
        paired.device().on_uncaptured_error(Arc::new(|fault| {
            error!("the graphics device refused something: {fault}");
        }));
        let lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        paired
            .device()
            .set_device_lost_callback(move |reason, message| {
                if matches!(reason, wgpu::DeviceLostReason::Unknown) {
                    error!("lost the graphics device: {message}");
                    flag.store(true, Ordering::Relaxed);
                }
            });
        let export_device_id = super::export::Images::offer(&paired);
        let (device, queue) = paired.into_parts();
        let caps = first.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|format| *format == wgpu::TextureFormat::Bgra8Unorm)
            .or_else(|| caps.formats.first().copied())
            .ok_or("the surface takes no format")?;
        let alpha_mode = if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            caps.alpha_modes[0]
        };
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else {
            warn!(
                modes = ?caps.present_modes,
                "the driver offers no mailbox presenting, so drawing one monitor can wait on \
                 another's refresh"
            );
            wgpu::PresentMode::Fifo
        };
        #[cfg(feature = "tracy")]
        let present_mode = if crate::tracy::fifo() {
            wgpu::PresentMode::Fifo
        } else {
            present_mode
        };
        ATLAS_SIDE.store(FIRST_ATLAS, Ordering::Relaxed);
        let (atlas, atlas_view) = atlas(&device, FIRST_ATLAS);
        let scaler = Scaler::new(&device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let screen = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: SCREEN_ROWS as u64 * size_of::<[f32; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut rows = [[0.0; 4]; SCREEN_ROWS];
        rows[0] = [size[0], size[1], 0.0, 0.0];
        queue.write_buffer(&screen, 0, must_cast_slice(&rows));
        let items = RefCell::new(sprite_room(&device, FIRST_ROOM));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
            5 => Float32x4,
            6 => Float32x4,
            7 => Float32x4,
            8 => Float32x4
        ];
        let blend = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Sprite>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: blend,
                        alpha: blend,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let bind_group = bind_group(
            &device,
            &pipeline,
            &screen,
            &atlas_view,
            (&sampler, &smooth),
        );
        Ok(Self {
            screen,
            size,
            instance,
            adapter,
            device,
            queue,
            pipeline,
            bind_group,
            atlas,
            atlas_view,
            samplers: (sampler, smooth),
            scaler,
            items,
            format,
            alpha_mode,
            present_mode,
            lost,
            export_device_id,
        })
    }

    /// A bigger atlas in place of the full one, empty; whether there was room to grow it.
    pub fn grow_atlas(&mut self) -> bool {
        let side = atlas_side() * 2;
        if side > MOST_ATLAS || side > self.device.limits().max_texture_dimension_2d {
            return false;
        }
        let (atlas, view) = atlas(&self.device, side);
        self.bind_group = bind_group(
            &self.device,
            &self.pipeline,
            &self.screen,
            &view,
            (&self.samplers.0, &self.samplers.1),
        );
        self.atlas = atlas;
        self.atlas_view = view;
        ATLAS_SIDE.store(side, Ordering::Relaxed);
        true
    }

    /// Whether the device is gone, and everything made on it has to be made again on a new one.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// Where [`Self::scale_into`] records, to [`Self::submit`] once for all of them.
    pub fn scaling(&self) -> wgpu::CommandEncoder {
        self.device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("scale"),
            })
    }

    pub fn submit(&self, encoder: wgpu::CommandEncoder) {
        self.queue.submit([encoder.finish()]);
    }

    pub(super) fn export_device_id(&self) -> u64 {
        self.export_device_id
    }

    pub fn can_scale(&self, source: &Image) -> bool {
        source
            .downcast_ref::<DeviceTexture>()
            .is_some_and(|frame| frame.same_device(self.export_device_id))
    }

    /// Draws `source` into the atlas at `slot`, scaled to fill `content`, the part of the slot
    /// it covers as shares of it, and clears the rest of the slot.
    pub fn scale_into(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        source: &Image,
        slot: [u32; 4],
        content: [f32; 4],
        opaque: bool,
    ) -> bool {
        let Some(frame) = source.downcast_ref::<DeviceTexture>() else {
            return false;
        };
        if !frame.same_device(self.export_device_id) {
            return false;
        }
        self.scaler.draw(
            &self.device,
            encoder,
            frame.texture(),
            &self.atlas_view,
            slot,
            content,
            opaque,
        );
        true
    }

    pub fn configure(&self, surface: &wgpu::Surface<'_>, width: u32, height: u32) {
        surface.configure(
            &self.device,
            &wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: self.format,
                width,
                height,
                present_mode: self.present_mode,
                #[cfg(not(feature = "tracy"))]
                desired_maximum_frame_latency: FRAME_LATENCY,
                #[cfg(feature = "tracy")]
                desired_maximum_frame_latency: crate::tracy::latency().unwrap_or(FRAME_LATENCY),
                alpha_mode: self.alpha_mode,
                color_space: wgpu::SurfaceColorSpace::Auto,
                view_formats: vec![],
            },
        );
    }

    /// `scale` is how many of its pixels make one of the sprites' units.
    pub fn draw(&self, surface: &wgpu::Surface<'_>, sprites: &[Sprite], scale: f32) -> Presented {
        let mut damage = Damage::default();
        self.draw_in(surface, sprites, scale, View::new(self.size), &mut damage)
    }

    /// As [`Self::draw`], on a surface `view` describes, telling the compositor only what changed
    /// since the frame `damage` last saw.
    pub fn draw_in(
        &self,
        surface: &wgpu::Surface<'_>,
        sprites: &[Sprite],
        scale: f32,
        view: View,
        damage: &mut Damage,
    ) -> Presented {
        self.present(surface, sprites, scale, view, Some(damage), None)
    }

    /// As [`Self::draw`], on a surface `size` big over what `under` records first, which has to
    /// cover all of it.
    pub fn draw_over(
        &self,
        surface: &wgpu::Surface<'_>,
        sprites: &[Sprite],
        scale: f32,
        size: [f32; 2],
        under: Under<'_>,
    ) -> Presented {
        self.present(surface, sprites, scale, View::new(size), None, Some(under))
    }

    /// Waits until all that was asked of the graphics card is done.
    pub fn finish(&self) {
        self.settle();
    }

    fn settle(&self) -> bool {
        if self.lost() {
            return false;
        }
        let polled = panic::catch_unwind(AssertUnwindSafe(|| {
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .is_ok()
        }));
        if polled.is_err() {
            self.lost.store(true, Ordering::Relaxed);
        }
        polled.unwrap_or(false)
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// What its surfaces hold.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Puts `sprites` where the shader finds them.
    fn upload(&self, sprites: &[Sprite], scale: f32, view: &View) {
        let mut items = self.items.borrow_mut();
        if items.size() < size_of_val(sprites) as u64 {
            *items = sprite_room(&self.device, sprites.len().next_power_of_two());
        }
        let [width, height] = view.size;
        let [x, y] = view.shift;
        let mut screen = [[0.0; 4]; SCREEN_ROWS];
        screen[0] = [width, height, scale, 0.0];
        screen[1] = [x, y, view.pieces.count as f32, 0.0];
        let (chain, pieces) = screen[2..].split_at_mut(view.chain.len());
        chain.copy_from_slice(&view.chain);
        pieces.copy_from_slice(&view.pieces.rows);
        self.queue
            .write_buffer(&self.screen, 0, must_cast_slice(&screen));
        self.queue.write_buffer(&items, 0, must_cast_slice(sprites));
    }

    fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
        sprites: usize,
    ) {
        let items = self.items.borrow();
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, items.slice(..));
        pass.draw(0..4, 0..sprites as u32);
    }

    /// What `sprites` look like on nothing, `view` drawn `pixels` big: blue first and
    /// premultiplied. Waits for the graphics card.
    pub fn picture_of(
        &self,
        sprites: &[Sprite],
        scale: f32,
        view: &View,
        pixels: [u32; 2],
    ) -> Option<Vec<u8>> {
        let [width, height] = pixels;
        if width == 0 || height == 0 {
            return None;
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.upload(sprites, scale, view);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.record(
            &mut encoder,
            &texture.create_view(&wgpu::TextureViewDescriptor::default()),
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            sprites.len(),
        );
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        let (sent, mapped) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |done| {
                let _ = sent.send(done.is_ok());
            });
        if !self.settle() || !mapped.recv().ok()? {
            return None;
        }
        let data = buffer.slice(..).get_mapped_range().ok()?;
        let mut picture: Vec<u8> = data
            .chunks_exact(row as usize)
            .flat_map(|line| &line[..(width * 4) as usize])
            .copied()
            .collect();
        if self.format == wgpu::TextureFormat::Rgba8Unorm {
            crate::picture::swap_red_blue(&mut picture);
        }
        Some(picture)
    }

    fn present(
        &self,
        surface: &wgpu::Surface<'_>,
        sprites: &[Sprite],
        scale: f32,
        view: View,
        damage: Option<&mut Damage>,
        under: Option<Under<'_>>,
    ) -> Presented {
        let upload = tracing::trace_span!("upload").entered();
        #[cfg(feature = "tracy")]
        let kept: Vec<Sprite> = sprites
            .iter()
            .filter(|sprite| !crate::tracy::skipped(sprite.params[1]))
            .copied()
            .collect();
        #[cfg(feature = "tracy")]
        let sprites = &kept[..];
        self.upload(sprites, scale, &view);
        let [width, height] = view.size;
        drop(upload);
        let acquire = tracing::trace_span!("acquire").entered();
        let current = surface.get_current_texture();
        drop(acquire);
        let frame = match current {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated => return Presented::Outdated,
            wgpu::CurrentSurfaceTexture::Lost => return Presented::Lost,
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => return Presented::Skipped,
        };
        let pixels = [frame.texture.width(), frame.texture.height()];
        let changed = damage.map_or_else(Vec::new, |damage| {
            damage.next(covered(sprites, &view, pixels), pixels)
        });
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let load = match under {
            Some(under) => {
                under(&mut encoder, &view);
                wgpu::LoadOp::Load
            }
            None => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        };
        self.record(&mut encoder, &view, load, sprites.len());
        tracing::trace_span!("submit").in_scope(|| self.queue.submit([encoder.finish()]));
        #[cfg(feature = "tracy")]
        if crate::tracy::gpu_wait() {
            tracing::trace_span!("gpu").in_scope(|| {
                let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            });
        }
        tracing::trace_span!("present")
            .in_scope(|| self.queue.present_with_damage(frame, &changed));
        tracing::trace!(
            target: "island::frames",
            width,
            height,
            sprites = sprites.len(),
            damage = ?changed,
            "presented"
        );
        Presented::Shown
    }
}

#[cfg(test)]
#[path = "renderer_test.rs"]
mod tests;
