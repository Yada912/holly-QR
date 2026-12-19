//! Colour helpers. Scanners threshold a *gamma-encoded* grey value that is a weighted sum of
//! R'G'B', so luminance modulation is done directly in that space: scaling a colour toward black
//! (or toward white) keeps its hue and changes scanner-grey linearly, which makes the smallest
//! change that reaches a target grey exact and cheap.

use crate::config::LumaModel;
use image::Rgba;

pub const W601: [f32; 3] = [0.299, 0.587, 0.114];
pub const WZX: [f32; 3] = [0.25, 0.5, 0.25];
pub const W709: [f32; 3] = [0.2126, 0.7152, 0.0722];

pub fn px3(p: &Rgba<u8>) -> [f32; 3] {
    [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]
}
pub fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}
pub fn to8(c: [f32; 3]) -> [u8; 3] {
    [to_u8(c[0]), to_u8(c[1]), to_u8(c[2])]
}

fn dot(w: [f32; 3], c: [f32; 3]) -> f32 {
    w[0] * c[0] + w[1] * c[1] + w[2] * c[2]
}

pub fn luma(c: [f32; 3], m: LumaModel) -> f32 {
    match m {
        LumaModel::Bt601 => dot(W601, c),
        LumaModel::Zxing => dot(WZX, c),
        LumaModel::Bt709 => dot(W709, c),
        LumaModel::Worst => dot(W601, c), // centre estimate; modulate() handles worst case
    }
}

fn luma_max(c: [f32; 3], m: LumaModel) -> f32 {
    match m {
        LumaModel::Worst => dot(W601, c).max(dot(WZX, c)).max(dot(W709, c)),
        _ => luma(c, m),
    }
}
fn luma_min(c: [f32; 3], m: LumaModel) -> f32 {
    match m {
        LumaModel::Worst => dot(W601, c).min(dot(WZX, c)).min(dot(W709, c)),
        _ => luma(c, m),
    }
}

/// Smallest hue-preserving change of `c` so that scanner grey is <= yt (dark) or >= yt (light).
pub fn modulate(c: [f32; 3], dark: bool, yt: f32, m: LumaModel) -> [f32; 3] {
    if dark {
        let y = luma_max(c, m);
        if y <= yt {
            return c;
        }
        let k = yt / y.max(1e-6);
        [c[0] * k, c[1] * k, c[2] * k]
    } else {
        let y = luma_min(c, m);
        if y >= yt {
            return c;
        }
        let k = (1.0 - yt) / (1.0 - y).max(1e-6);
        [1.0 - (1.0 - c[0]) * k, 1.0 - (1.0 - c[1]) * k, 1.0 - (1.0 - c[2]) * k]
    }
}

/// sRGB -> CIELAB (D65), for perceptual difference metrics.
pub fn lab(c: [f32; 3]) -> [f32; 3] {
    let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let (r, g, b) = (lin(c[0]), lin(c[1]), lin(c[2]));
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

pub fn delta_e(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (p, q) = (lab(a), lab(b));
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}
