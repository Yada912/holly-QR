//! Camera simulation: what a phone hands to the decoder after optics, sensor and compression.

use crate::config::{LumaModel, Rgb};
use image::{GrayImage, Luma, RgbaImage};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// resample so one module is `px` pixels (cameras usually see 3-8 px per module)
    Scale { px: f32 },
    Blur { sigma: f32 },
    Noise { sigma: f32 },
    Jpeg { quality: u8 },
    Rotate { deg: f32 },
    /// keystone: top edge shrunk by `amount` (0..0.5)
    Perspective { amount: f32 },
    /// left-to-right illumination ramp: multiply by 1-amount .. 1
    Light { amount: f32 },
    /// contrast/brightness of the capture: v = (v-0.5)*gain+0.5+offset
    Exposure { gain: f32, offset: f32 },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scenario {
    pub name: String,
    pub ops: Vec<Op>,
}

fn sc(name: &str, ops: Vec<Op>) -> Scenario {
    Scenario { name: name.into(), ops }
}

/// Default capture conditions used for scoring. Chosen to bracket a decent phone camera.
pub fn standard() -> Vec<Scenario> {
    use Op::*;
    vec![
        sc("clean-6px", vec![Scale { px: 6.0 }]),
        sc("small-3px", vec![Scale { px: 3.0 }, Blur { sigma: 0.5 }]),
        sc("blur", vec![Scale { px: 5.0 }, Blur { sigma: 1.2 }]),
        sc("noise-jpeg", vec![Scale { px: 5.0 }, Noise { sigma: 0.05 }, Jpeg { quality: 60 }]),
        sc("tilt", vec![Scale { px: 5.0 }, Perspective { amount: 0.15 }, Rotate { deg: 8.0 }]),
        sc("light", vec![Scale { px: 5.0 }, Light { amount: 0.5 }, Exposure { gain: 0.8, offset: -0.05 }]),
        sc("combo", vec![Scale { px: 4.0 }, Rotate { deg: 5.0 }, Blur { sigma: 0.8 }, Noise { sigma: 0.03 }, Jpeg { quality: 70 }]),
    ]
}

/// Close-up captures only (>= 5 px per module): a phone held near a print or screen.
pub fn near() -> Vec<Scenario> {
    use Op::*;
    vec![
        sc("clean-6px", vec![Scale { px: 6.0 }]),
        sc("blur-5px", vec![Scale { px: 5.0 }, Blur { sigma: 1.0 }]),
        sc("noise-jpeg", vec![Scale { px: 5.0 }, Noise { sigma: 0.05 }, Jpeg { quality: 60 }]),
        sc("tilt", vec![Scale { px: 6.0 }, Perspective { amount: 0.15 }, Rotate { deg: 8.0 }]),
        sc("light", vec![Scale { px: 6.0 }, Light { amount: 0.5 }, Exposure { gain: 0.8, offset: -0.05 }]),
    ]
}

/// Harsher set for "survives anything" claims.
pub fn harsh() -> Vec<Scenario> {
    use Op::*;
    let mut v = standard();
    v.push(sc("tiny-2.5px", vec![Scale { px: 2.5 }, Blur { sigma: 0.6 }]));
    v.push(sc("dim-noisy", vec![Scale { px: 4.0 }, Exposure { gain: 0.5, offset: -0.15 }, Noise { sigma: 0.06 }]));
    v.push(sc("steep", vec![Scale { px: 6.0 }, Perspective { amount: 0.3 }, Rotate { deg: 20.0 }, Blur { sigma: 0.8 }]));
    v
}

pub fn to_gray(img: &RgbaImage, model: LumaModel, bg: Rgb) -> GrayImage {
    let mut g = GrayImage::new(img.width(), img.height());
    for (o, p) in g.pixels_mut().zip(img.pixels()) {
        let a = p[3] as f32 / 255.0;
        let c = [
            (p[0] as f32 * a + bg.0 as f32 * (1.0 - a)) / 255.0,
            (p[1] as f32 * a + bg.1 as f32 * (1.0 - a)) / 255.0,
            (p[2] as f32 * a + bg.2 as f32 * (1.0 - a)) / 255.0,
        ];
        *o = Luma([crate::color::to_u8(crate::color::luma(c, model))]);
    }
    g
}

fn bilinear(img: &GrayImage, x: f32, y: f32, fill: f32) -> f32 {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (x0, y0) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let g = |xx: i64, yy: i64| if xx < 0 || yy < 0 || xx >= w || yy >= h { fill } else { img.get_pixel(xx as u32, yy as u32)[0] as f32 };
    let a = g(x0, y0) * (1.0 - fx) + g(x0 + 1, y0) * fx;
    let b = g(x0, y0 + 1) * (1.0 - fx) + g(x0 + 1, y0 + 1) * fx;
    a * (1.0 - fy) + b * fy
}

fn warp<F: Fn(f32, f32) -> (f32, f32)>(img: &GrayImage, w: u32, h: u32, inv: F) -> GrayImage {
    let mut o = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = inv(x as f32 + 0.5, y as f32 + 0.5);
            o.put_pixel(x, y, Luma([bilinear(img, sx - 0.5, sy - 0.5, 255.0).round().clamp(0.0, 255.0) as u8]));
        }
    }
    o
}

pub fn apply(img: &GrayImage, ops: &[Op], module_px: f32, seed: u64) -> GrayImage {
    let mut g = img.clone();
    let mut mpx = module_px;
    let mut rng = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) | 1;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 11) as f32 / (1u64 << 53) as f32
    };
    for op in ops {
        match *op {
            Op::Scale { px } => {
                let s = px / mpx;
                let (w, h) = (((g.width() as f32 * s).round() as u32).max(8), ((g.height() as f32 * s).round() as u32).max(8));
                g = image::imageops::resize(&g, w, h, image::imageops::FilterType::Triangle);
                mpx = px;
            }
            Op::Blur { sigma } => g = image::imageops::blur(&g, sigma),
            Op::Noise { sigma } => {
                for p in g.pixels_mut() {
                    let (u1, u2) = (next().max(1e-9), next());
                    let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f32::consts::PI * u2).cos();
                    p[0] = (p[0] as f32 + z * sigma * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
            Op::Jpeg { quality } => {
                let mut buf = vec![];
                let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality);
                if g.write_with_encoder(enc).is_ok() {
                    if let Ok(d) = image::load_from_memory(&buf) {
                        g = d.to_luma8();
                    }
                }
            }
            Op::Rotate { deg } => {
                let (w, h) = (g.width() as f32, g.height() as f32);
                let r = deg.to_radians();
                let (c, s) = (r.cos(), r.sin());
                let nw = (w * c.abs() + h * s.abs()).ceil() as u32 + 8;
                let nh = (w * s.abs() + h * c.abs()).ceil() as u32 + 8;
                let (cx, cy, ncx, ncy) = (w / 2.0, h / 2.0, nw as f32 / 2.0, nh as f32 / 2.0);
                g = warp(&g, nw, nh, |x, y| {
                    let (dx, dy) = (x - ncx, y - ncy);
                    (c * dx + s * dy + cx, -s * dx + c * dy + cy)
                });
            }
            Op::Perspective { amount } => {
                // true homography: top edge shrunk by `amount` (a camera looking up at the code)
                let (w, h) = (g.width() as f32, g.height() as f32);
                let pad = 4.0;
                let k = amount * w / 2.0;
                let quad = [(pad + k, pad), (pad + w - k, pad), (pad + w, pad + h), (pad, pad + h)];
                let inv = invert3(square_to_quad(quad));
                g = warp(&g, w as u32 + 8, h as u32 + 8, |x, y| {
                    let d = inv[6] * x + inv[7] * y + inv[8];
                    let u = (inv[0] * x + inv[1] * y + inv[2]) / d;
                    let v = (inv[3] * x + inv[4] * y + inv[5]) / d;
                    (u * w, v * h)
                });
            }
            Op::Light { amount } => {
                let w = g.width() as f32;
                for (x, _, p) in g.enumerate_pixels_mut() {
                    let f = 1.0 - amount * (1.0 - x as f32 / w);
                    p[0] = (p[0] as f32 * f).round() as u8;
                }
            }
            Op::Exposure { gain, offset } => {
                for p in g.pixels_mut() {
                    let v = (p[0] as f32 / 255.0 - 0.5) * gain + 0.5 + offset;
                    p[0] = crate::color::to_u8(v);
                }
            }
        }
    }
    g
}

/// Heckbert's unit-square -> quad projective map, row-major 3x3.
fn square_to_quad(q: [(f32, f32); 4]) -> [f32; 9] {
    let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q;
    let (dx1, dx2, dx3) = (x1 - x2, x3 - x2, x0 - x1 + x2 - x3);
    let (dy1, dy2, dy3) = (y1 - y2, y3 - y2, y0 - y1 + y2 - y3);
    let den = dx1 * dy2 - dx2 * dy1;
    let g = (dx3 * dy2 - dx2 * dy3) / den;
    let h = (dx1 * dy3 - dx3 * dy1) / den;
    [x1 - x0 + g * x1, x3 - x0 + h * x3, x0, y1 - y0 + g * y1, y3 - y0 + h * y3, y0, g, h, 1.0]
}

fn invert3(m: [f32; 9]) -> [f32; 9] {
    let [a, b, c, d, e, f, g, h, i] = m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    [
        (e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det,
        (f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det,
        (d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det,
    ]
}
