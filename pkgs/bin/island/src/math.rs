//! Easing, blending and colour conversion shared by everything that animates or paints.

pub fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0 at `from` or before, 1 at `to` or past, easing in and out between; either way round.
pub fn smooth(from: f32, to: f32, at: f32) -> f32 {
    smoothstep((at - from) / (to - from))
}

pub fn mix(from: f32, to: f32, at: f32) -> f32 {
    from + (to - from) * at
}

/// From one color to another, `at` of the way, both premultiplied.
pub fn mixed(from: [f32; 4], to: [f32; 4], at: f32) -> [f32; 4] {
    std::array::from_fn(|index| mix(from[index], to[index], at))
}

/// How far along the browser's `cubic-bezier(x1, y1, x2, y2)` the share `t` of the time is.
pub fn bezier([x1, y1, x2, y2]: [f32; 4], t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let along = |u: f32, a: f32, b: f32| {
        3.0 * a * u * (1.0 - u).powi(2) + 3.0 * b * u * u * (1.0 - u) + u.powi(3)
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..22 {
        let middle = (low + high) / 2.0;
        if along(middle, x1, x2) < t {
            low = middle;
        } else {
            high = middle;
        }
    }
    along((low + high) / 2.0, y1, y2)
}

/// From a color packed as `0xrrggbb`.
pub fn rgb(rgb: u32) -> [f32; 3] {
    let [_, r, g, b] = rgb.to_be_bytes().map(|channel| f32::from(channel) / 255.0);
    [r, g, b]
}

/// From a color packed as `0xrrggbb`, opaque.
pub fn color(rgb: u32) -> [f32; 4] {
    let [r, g, b] = self::rgb(rgb);
    [r, g, b, 1.0]
}
