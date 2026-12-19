//! Renderer: picture + symbol -> RGBA image, applying the *minimum* change the scanner needs.
//!
//! Model of what scanners actually look at (see research paper §2):
//!  * grey value = weighted sum of R'G'B' (`LumaModel`)
//!  * binarisation against a *local* threshold (local mean over a few modules)
//!  * finder detection on run lengths 1:1:3:1:1 along scan lines (ZXing, ZBar, quirc) or a CNN (WeChat)
//!  * one sample (or a small patch) near each module centre after a perspective fit
//! Everything the model says is ignored is left to the picture.

use crate::color::*;
use crate::config::*;
use crate::qart::{self, QartStats};
use crate::qr::*;
use anyhow::{anyhow, Result};
use image::{Rgba, RgbaImage};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub enum Prim {
    Rect { x: f32, y: f32, w: f32, h: f32, rx: f32 },
    Circle { cx: f32, cy: f32, r: f32 },
    Diamond { cx: f32, cy: f32, r: f32 },
}

#[derive(Clone, Debug, Serialize)]
pub struct Painted {
    pub prim: Prim,
    pub color: [u8; 3],
    pub alpha: f32,
}

pub struct Rendered {
    pub image: RgbaImage,
    /// the toned picture without any code (None when no picture)
    pub base: Option<RgbaImage>,
    pub symbol: Symbol,
    pub module_px: u32,
    pub quiet: u32,
    pub qart: Option<QartStats>,
    pub sacrificed_codewords: usize,
    pub corrected_modules: usize,
    /// flat vector description (used for SVG)
    pub shapes: Vec<Painted>,
    pub width: u32,
}

impl Rendered {
    pub fn report(&self) -> serde_json::Value {
        let s = &self.symbol;
        serde_json::json!({
            "version": s.layout.version, "ecc": s.layout.ecc, "mask": s.mask, "modules": s.size(),
            "width_px": self.width, "module_px": self.module_px, "quiet_zone": self.quiet,
            "qart": self.qart, "sacrificed_codewords": self.sacrificed_codewords,
            "corrected_modules": self.corrected_modules,
        })
    }
}

pub fn load_picture(path: &str, w: u32, fit: Fit, bg: Rgb) -> Result<RgbaImage> {
    let img = image::open(path).map_err(|e| anyhow!("cannot open image {path}: {e}"))?.to_rgba8();
    Ok(fit_picture(&img, w, fit, bg))
}

pub fn fit_picture(img: &RgbaImage, w: u32, fit: Fit, bg: Rgb) -> RgbaImage {
    use image::imageops::{resize, FilterType};
    let (iw, ih) = img.dimensions();
    let mut out = RgbaImage::from_pixel(w, w, Rgba([bg.0, bg.1, bg.2, 255]));
    match fit {
        Fit::Stretch => out = resize(img, w, w, FilterType::Lanczos3),
        Fit::Cover | Fit::Contain => {
            let s = if fit == Fit::Cover { (w as f32 / iw as f32).max(w as f32 / ih as f32) } else { (w as f32 / iw as f32).min(w as f32 / ih as f32) };
            let (nw, nh) = (((iw as f32 * s).round() as u32).max(1), ((ih as f32 * s).round() as u32).max(1));
            let r = resize(img, nw, nh, FilterType::Lanczos3);
            let ox = (w as i64 - nw as i64) / 2;
            let oy = (w as i64 - nh as i64) / 2;
            image::imageops::overlay(&mut out, &r, ox, oy);
        }
    }
    // flatten alpha onto bg
    for p in out.pixels_mut() {
        let a = p[3] as f32 / 255.0;
        for c in 0..3 {
            let b = [bg.0, bg.1, bg.2][c] as f32;
            p[c] = (p[c] as f32 * a + b * (1.0 - a)).round() as u8;
        }
        p[3] = 255;
    }
    out
}

/// Integral-image box mean of a single-channel f32 map.
pub fn box_mean(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let mut ii = vec![0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0f64;
        for x in 0..w {
            row += src[y * w + x] as f64;
            ii[(y + 1) * (w + 1) + x + 1] = ii[y * (w + 1) + x + 1] + row;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(radius), (y + radius + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(radius), (x + radius + 1).min(w));
            let s = ii[y1 * (w + 1) + x1] - ii[y0 * (w + 1) + x1] - ii[y1 * (w + 1) + x0] + ii[y0 * (w + 1) + x0];
            out[y * w + x] = (s / ((y1 - y0) * (x1 - x0)) as f64) as f32;
        }
    }
    out
}

fn shape_dist(shape: Shape, u: f32, v: f32) -> f32 {
    let (a, b) = (u.abs(), v.abs());
    match shape {
        Shape::Square => a.max(b),
        Shape::Circle => (a * a + b * b).sqrt(),
        Shape::Diamond => a + b,
        Shape::Rounded => (a.powi(4) + b.powi(4)).powf(0.25),
    }
}

/// coverage 0..1 of a core of half-size `half` (module units) with feather `f` at offset (u,v)
fn coverage(shape: Shape, u: f32, v: f32, half: f32, f: f32) -> f32 {
    let half = if shape == Shape::Diamond { half * 1.25 } else { half };
    let d = shape_dist(shape, u, v);
    if f <= 1e-4 {
        return if d <= half { 1.0 } else { 0.0 };
    }
    ((half + f * 0.5 - d) / f).clamp(0.0, 1.0)
}

struct Ctx<'a> {
    cfg: &'a Config,
    has_pic: bool,
    ms: f32,
    q: f32,
    /// threshold estimate per pixel from the picture (decides what the picture "wants")
    thr: Vec<f32>,
    /// threshold the corrections are drawn against (refined from the finished image)
    thr_d: Vec<f32>,
}

impl<'a> Ctx<'a> {
    fn target_luma(&self, dark: bool, t: f32, margin: f32) -> f32 {
        if dark {
            (t - margin).clamp(0.0, 0.97)
        } else {
            (t + margin).clamp(0.03, 1.0)
        }
    }
    /// colour that encodes `dark` with given margin starting from picture colour c
    fn encode_color(&self, c: [f32; 3], dark: bool, t: f32, margin: f32, mode: ColorMode) -> [f32; 3] {
        let yt = self.target_luma(dark, t, margin);
        let mode = if !self.has_pic && mode == ColorMode::Keep { ColorMode::Ink } else { mode };
        match mode {
            ColorMode::Ink => {
                let k = if dark { self.cfg.dark } else { self.cfg.light };
                [k.0 as f32 / 255.0, k.1 as f32 / 255.0, k.2 as f32 / 255.0]
            }
            ColorMode::Gray => {
                let y = luma(c, self.cfg.luma);
                let y2 = if dark { y.min(yt) } else { y.max(yt) };
                [y2; 3]
            }
            ColorMode::Keep => modulate(c, dark, yt, self.cfg.luma),
        }
    }
}

/// Render a configuration. `strength` (optional, one per module) scales each module's margin;
/// the optimiser uses it to spend contrast only where a scanner model says it is needed.
pub fn render(cfg: &Config, strength: Option<&[f32]>) -> Result<Rendered> {
    render_with_picture(cfg, strength, None)
}

pub fn render_with_picture(cfg: &Config, strength: Option<&[f32]>, picture: Option<&RgbaImage>) -> Result<Rendered> {
    let first = render_pass(cfg, strength, picture, None)?;
    if first.base.is_none() || cfg.threshold_passes <= 1 {
        return Ok(first);
    }
    // Fixed-point refinement: the scanner thresholds the *finished* image, whose local mean is
    // shifted by the corrections themselves. Re-target against that.
    let mut r = first;
    for _ in 1..cfg.threshold_passes {
        let w = r.width as usize;
        let y: Vec<f32> = r.image.pixels().map(|p| luma(px3(p), cfg.luma)).collect();
        let rad = ((cfg.threshold_window * cfg.module_px as f32) / 2.0).max(1.0) as usize;
        let t: Vec<f32> = box_mean(&y, w, w, rad).into_iter().map(|t| t.clamp(0.2, 0.8)).collect();
        r = render_pass(cfg, strength, picture, Some(&t))?;
    }
    Ok(r)
}

fn render_pass(cfg: &Config, strength: Option<&[f32]>, picture: Option<&RgbaImage>, thr_draw: Option<&[f32]>) -> Result<Rendered> {
    let plan = plan_data(&cfg.text, cfg.mode, cfg.ecc, cfg.min_version.max(1), cfg.max_version.clamp(1, 40))
        .ok_or_else(|| anyhow!("text does not fit in versions {}..{} at ECC {:?}", cfg.min_version, cfg.max_version, cfg.ecc))?;
    let layout = Layout::new(plan.version, plan.ecc);
    let n = layout.size;
    let ms = cfg.module_px.max(1);
    let q = cfg.quiet_zone;
    let wpx = (n as u32 + 2 * q) * ms;
    let w = wpx as usize;

    // ---- picture
    let pic: Option<RgbaImage> = match (picture, &cfg.image) {
        (Some(p), _) => Some(fit_picture(p, wpx, cfg.fit, cfg.light)),
        (None, Some(path)) if !path.is_empty() => Some(load_picture(path, wpx, cfg.fit, cfg.light)?),
        _ => None,
    };
    let has_pic = pic.is_some();
    let mut base = pic.unwrap_or_else(|| RgbaImage::from_pixel(wpx, wpx, Rgba([cfg.light.0, cfg.light.1, cfg.light.2, 255])));
    if has_pic && (cfg.contrast != 1.0 || cfg.brightness != 0.0) {
        for p in base.pixels_mut() {
            for c in 0..3 {
                let v = p[c] as f32 / 255.0;
                let v = ((v - 0.5) * cfg.contrast + 0.5 + cfg.brightness).clamp(0.0, 1.0);
                p[c] = (v * 255.0).round() as u8;
            }
        }
    }
    let ymap: Vec<f32> = base.pixels().map(|p| luma(px3(p), cfg.luma)).collect();
    let rad = ((cfg.threshold_window * ms as f32) / 2.0).max(1.0) as usize;
    let thr: Vec<f32> = if has_pic { box_mean(&ymap, w, w, rad).into_iter().map(|t| t.clamp(0.3, 0.7)).collect() } else { vec![0.5; w * w] };

    let thr_d = thr_draw.map(|t| t.to_vec()).unwrap_or_else(|| thr.clone());
    let ctx = Ctx { cfg, has_pic, ms: ms as f32, q: q as f32, thr, thr_d };
    let mpos = |x: usize| -> usize { if cfg.mirror { n - 1 - x } else { x } };
    // centre pixel of module (x,y) in canvas
    let centre = |x: usize, y: usize| -> (usize, usize) {
        let cx = ((mpos(x) as f32 + ctx.q + 0.5) * ctx.ms) as usize;
        let cy = ((y as f32 + ctx.q + 0.5) * ctx.ms) as usize;
        (cx.min(w - 1), cy.min(w - 1))
    };

    // ---- what the picture "wants" per module
    let core_r = ((cfg.data.core * ms as f32) / 2.0).max(0.5) as i64;
    let mut want = vec![None; n * n];
    let mut weight = vec![0f32; n * n];
    let mut seed: u64 = 0x9E3779B97F4A7C15;
    if has_pic {
        for y in 0..n {
            for x in 0..n {
                let (cx, cy) = centre(x, y);
                let (mut s, mut c) = (0.0, 0.0);
                for dy in -core_r..=core_r {
                    for dx in -core_r..=core_r {
                        let (px, py) = (cx as i64 + dx, cy as i64 + dy);
                        if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < w {
                            s += ymap[py as usize * w + px as usize];
                            c += 1.0;
                        }
                    }
                }
                let yv = s / c;
                let t = ctx.thr[cy * w + cx];
                let dark = yv < t;
                want[y * n + x] = Some(dark ^ cfg.invert);
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                weight[y * n + x] = (yv - t).abs() + (seed % 1000) as f32 * 1e-6;
            }
        }
    }

    // ---- choose mask + data bits
    let mut qstats = None;
    let symbol = if has_pic {
        let masks: Vec<u8> = cfg.mask.map(|m| vec![m]).unwrap_or((0..8).collect());
        let mut best: Option<(f64, Symbol, Option<QartStats>)> = None;
        for m in masks {
            let (sym, st) = if cfg.qart {
                let (s, st) = qart::steer(&plan, &layout, m, &want, &weight);
                (s, Some(st))
            } else {
                (build_symbol(&layout, make_codewords(&layout, &plan.data), m, plan.fixed), None)
            };
            let mut score = qart::function_agreement(&layout, m, &want, &weight);
            for k in 0..n * n {
                if layout.roles[k] == Role::Data {
                    if let Some(wd) = want[k] {
                        score += if sym.modules[k] == wd { weight[k] as f64 } else { -(weight[k] as f64) };
                    }
                }
            }
            if best.as_ref().map_or(true, |b| score > b.0) {
                best = Some((score, sym, st));
            }
        }
        let (_, s, st) = best.unwrap();
        qstats = st;
        s
    } else {
        let cw = make_codewords(&layout, &plan.data);
        match cfg.mask {
            Some(m) => build_symbol(&layout, cw, m, plan.fixed),
            None => (0..8).map(|m| build_symbol(&layout, cw.clone(), m, plan.fixed)).min_by_key(penalty).unwrap(),
        }
    };
    let bit = |k: usize| symbol.modules[k] ^ cfg.invert;

    // ---- error budget: leave the most expensive codewords of each block uncorrected
    let mut skip = vec![false; n * n];
    let mut sacrificed = 0;
    if has_pic && cfg.error_budget > 0.0 {
        let nb = layout.blocks.len();
        let mut cost: Vec<Vec<f32>> = layout.blocks.iter().map(|b| vec![0.0; b.data_len + b.ecc_len]).collect();
        for k in 0..n * n {
            if let Some(r) = layout.bitref[k] {
                let wd = want[k].unwrap_or(false);
                if wd != bit(k) {
                    cost[r.block as usize][r.cw as usize] += weight[k] + cfg.data.margin;
                }
            }
        }
        let mut drop: Vec<Vec<bool>> = cost.iter().map(|c| vec![false; c.len()]).collect();
        for b in 0..nb {
            let cap = layout.blocks[b].ecc_len / 2;
            let e = (cfg.error_budget.clamp(0.0, 1.0) * cap as f32).floor() as usize;
            let mut idx: Vec<usize> = (0..cost[b].len()).collect();
            idx.sort_by(|&i, &j| cost[b][j].partial_cmp(&cost[b][i]).unwrap());
            for &i in idx.iter().take(e) {
                if cost[b][i] > 0.0 {
                    drop[b][i] = true;
                    sacrificed += 1;
                }
            }
        }
        for k in 0..n * n {
            if let Some(r) = layout.bitref[k] {
                if drop[r.block as usize][r.cw as usize] {
                    skip[k] = true;
                }
            }
        }
    }

    // ---- draw
    let transparent = cfg.transparent;
    let mut out: Vec<[f32; 4]> = base
        .pixels()
        .map(|p| {
            let c = px3(p);
            if transparent {
                [c[0], c[1], c[2], 0.0]
            } else {
                [c[0], c[1], c[2], 1.0]
            }
        })
        .collect();
    let basef: Vec<[f32; 3]> = base.pixels().map(px3).collect();
    let mut shapes: Vec<Painted> = vec![];

    // quiet zone
    let lo = (q * ms) as usize;
    let hi = ((q + n as u32) * ms) as usize;
    let quiet_dark = cfg.invert;
    for y in 0..w {
        for x in 0..w {
            if x >= lo && x < hi && y >= lo && y < hi {
                continue;
            }
            let o = &mut out[y * w + x];
            match cfg.quiet {
                QuietMode::Image => {
                    if cfg.quiet_lighten > 0.0 && has_pic && !transparent {
                        let c = ctx.encode_color(basef[y * w + x], quiet_dark, 0.5, 0.0, ColorMode::Ink);
                        for i in 0..3 {
                            o[i] = o[i] * (1.0 - cfg.quiet_lighten) + c[i] * cfg.quiet_lighten;
                        }
                    }
                }
                QuietMode::Solid => {
                    let c = if quiet_dark { cfg.dark } else { cfg.light };
                    *o = [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0, 1.0];
                }
                QuietMode::Transparent => o[3] = 0.0,
            }
        }
    }
    if cfg.quiet == QuietMode::Solid {
        let c = if quiet_dark { cfg.dark } else { cfg.light };
        shapes.push(Painted { prim: Prim::Rect { x: 0.0, y: 0.0, w: w as f32, h: w as f32, rx: 0.0 }, color: [c.0, c.1, c.2], alpha: 1.0 });
    }

    let mut corrected = 0usize;
    // per-module drawing
    let draw_module = |x: usize, y: usize, dark: bool, st: &ModuleStyle, strength: f32, out: &mut Vec<[f32; 4]>, shapes: &mut Vec<Painted>| -> bool {
        if !st.enabled || st.core <= 0.0 {
            return false;
        }
        let mx = mpos(x) as f32 + ctx.q;
        let my = y as f32 + ctx.q;
        let x0 = (mx * ctx.ms) as usize;
        let y0 = (my * ctx.ms) as usize;
        let x1 = (((mx + 1.0) * ctx.ms) as usize).min(w);
        let y1 = (((my + 1.0) * ctx.ms) as usize).min(w);
        let half = st.core / 2.0;
        let margin = st.margin * strength;
        let (ccx, ccy) = centre(x, y);
        let tc = ctx.thr_d[ccy * w + ccx];
        // flat colour: mean of core
        let mut mean = [0f32; 3];
        let mut cnt = 0.0;
        for py in y0..y1 {
            for px in x0..x1 {
                let u = (px as f32 + 0.5) / ctx.ms - mx - 0.5;
                let v = (py as f32 + 0.5) / ctx.ms - my - 0.5;
                if coverage(st.shape, u, v, half, 0.0) > 0.0 {
                    let b = basef[py * w + px];
                    for i in 0..3 {
                        mean[i] += b[i];
                    }
                    cnt += 1.0;
                }
            }
        }
        if cnt == 0.0 {
            return false;
        }
        for v in mean.iter_mut() {
            *v /= cnt;
        }
        let flat = ctx.encode_color(mean, dark, tc, margin, st.color);
        let flat_needed = ctx.cfg.fill == Fill::Flat || transparent || st.color == ColorMode::Ink || !ctx.has_pic;
        // does the picture already satisfy the target at the centre? then skip entirely (vector output too)
        let yt = ctx.target_luma(dark, tc, margin);
        let ym = luma(mean, ctx.cfg.luma);
        let already = ctx.has_pic && st.color != ColorMode::Ink && if dark { ym <= yt } else { ym >= yt };
        if already && !transparent {
            return false;
        }
        let mut changed = false;
        for py in y0..y1 {
            for px in x0..x1 {
                let u = (px as f32 + 0.5) / ctx.ms - mx - 0.5;
                let v = (py as f32 + 0.5) / ctx.ms - my - 0.5;
                let a = coverage(st.shape, u, v, half, st.feather);
                if a <= 0.0 {
                    continue;
                }
                let i = py * w + px;
                let c2 = if flat_needed { flat } else { ctx.encode_color(basef[i], dark, ctx.thr_d[i], margin, st.color) };
                let o = &mut out[i];
                for k in 0..3 {
                    o[k] = o[k] * (1.0 - a) + c2[k] * a;
                }
                o[3] = o[3] * (1.0 - a) + a;
                changed = true;
            }
        }
        if changed {
            let s = ctx.ms;
            let (cx, cy) = ((mx + 0.5) * s, (my + 0.5) * s);
            let r = half * s;
            let prim = match st.shape {
                Shape::Square => Prim::Rect { x: cx - r, y: cy - r, w: 2.0 * r, h: 2.0 * r, rx: 0.0 },
                Shape::Rounded => Prim::Rect { x: cx - r, y: cy - r, w: 2.0 * r, h: 2.0 * r, rx: r * 0.45 },
                Shape::Circle => Prim::Circle { cx, cy, r },
                Shape::Diamond => Prim::Diamond { cx, cy, r: r * 1.25 },
            };
            shapes.push(Painted { prim, color: to8(flat), alpha: 1.0 });
        }
        changed
    };

    // ring-drawn patterns (finder / alignment)
    let draw_rings = |cx_m: f32, cy_m: f32, levels: &[(f32, bool)], st: &PatternStyle, out: &mut Vec<[f32; 4]>, shapes: &mut Vec<Painted>| {
        let rmax = levels.last().unwrap().0;
        let s = ctx.ms;
        let pcx = (cx_m + ctx.q) * s;
        let pcy = (cy_m + ctx.q) * s;
        let x0 = ((pcx - rmax * s).floor().max(0.0)) as usize;
        let y0 = ((pcy - rmax * s).floor().max(0.0)) as usize;
        let x1 = ((pcx + rmax * s).ceil() as usize).min(w);
        let y1 = ((pcy + rmax * s).ceil() as usize).min(w);
        let tc = ctx.thr_d[(pcy as usize).min(w - 1) * w + (pcx as usize).min(w - 1)];
        // mean picture colour per level (for flat/SVG)
        let mut means = vec![[0f32; 4]; levels.len()];
        let level_of = |px: usize, py: usize| -> Option<usize> {
            let u = (px as f32 + 0.5 - pcx) / s;
            let v = (py as f32 + 0.5 - pcy) / s;
            let d = shape_dist(st.shape, u, v);
            levels.iter().position(|(r, _)| d < *r)
        };
        for py in y0..y1 {
            for px in x0..x1 {
                if let Some(l) = level_of(px, py) {
                    let b = basef[py * w + px];
                    for i in 0..3 {
                        means[l][i] += b[i];
                    }
                    means[l][3] += 1.0;
                }
            }
        }
        let flat: Vec<[f32; 3]> = means
            .iter()
            .zip(levels)
            .map(|(m, (_, dark))| {
                let c = if m[3] > 0.0 { [m[0] / m[3], m[1] / m[3], m[2] / m[3]] } else { [0.5; 3] };
                ctx.encode_color(c, *dark ^ ctx.cfg.invert, tc, st.margin, st.color)
            })
            .collect();
        let use_flat = ctx.cfg.fill == Fill::Flat || transparent || st.color == ColorMode::Ink || !ctx.has_pic;
        for py in y0..y1 {
            for px in x0..x1 {
                let Some(l) = level_of(px, py) else { continue };
                let dark = levels[l].1 ^ ctx.cfg.invert;
                if !levels[l].1 && !st.draw_light {
                    continue;
                }
                let i = py * w + px;
                let c2 = if use_flat { flat[l] } else { ctx.encode_color(basef[i], dark, ctx.thr_d[i], st.margin, st.color) };
                out[i] = [c2[0], c2[1], c2[2], 1.0];
            }
        }
        // SVG: painter's order, outermost first
        for (l, (r, d)) in levels.iter().enumerate().rev() {
            if !*d && !st.draw_light {
                continue;
            }
            let rr = r * s;
            let prim = match st.shape {
                Shape::Circle => Prim::Circle { cx: pcx, cy: pcy, r: rr },
                Shape::Diamond => Prim::Diamond { cx: pcx, cy: pcy, r: rr },
                Shape::Rounded => Prim::Rect { x: pcx - rr, y: pcy - rr, w: 2.0 * rr, h: 2.0 * rr, rx: rr * 0.4 },
                Shape::Square => Prim::Rect { x: pcx - rr, y: pcy - rr, w: 2.0 * rr, h: 2.0 * rr, rx: 0.0 },
            };
            shapes.push(Painted { prim, color: to8(flat[l]), alpha: 1.0 });
        }
    };

    let finder_levels = [(0.0f32, true), (1.5, true), (2.5, false), (3.5, true), (4.5, false)];
    let align_levels = [(0.0f32, true), (0.5, true), (1.5, false), (2.5, true)];
    // drop zero radius placeholder
    let finder_levels: Vec<(f32, bool)> = finder_levels[1..].to_vec();
    let align_levels: Vec<(f32, bool)> = align_levels[1..].to_vec();

    for y in 0..n {
        for x in 0..n {
            let k = y * n + x;
            let s = strength.map_or(1.0, |s| s[k]);
            let role = layout.roles[k];
            let st: Option<&ModuleStyle> = match role {
                Role::Data => Some(&cfg.data),
                Role::Remainder => None,
                Role::Timing => Some(&cfg.timing),
                Role::Format | Role::Version | Role::DarkModule => Some(&cfg.format),
                Role::Finder | Role::Separator => (cfg.finder.geometry == PatternGeometry::Modules).then_some(&cfg.finder.module),
                Role::Alignment => (cfg.alignment.geometry == PatternGeometry::Modules).then_some(&cfg.alignment.module),
            };
            if let Some(st) = st {
                if role == Role::Separator && !cfg.finder.draw_light {
                    continue;
                }
                if skip[k] {
                    continue;
                }
                if draw_module(x, y, bit(k), st, s, &mut out, &mut shapes) && role == Role::Data {
                    corrected += 1;
                }
            }
        }
    }
    if cfg.finder.geometry == PatternGeometry::Rings {
        for &(fx, fy) in &[(3.5f32, 3.5f32), (n as f32 - 3.5, 3.5), (3.5, n as f32 - 3.5)] {
            let fx = if cfg.mirror { n as f32 - fx } else { fx };
            draw_rings(fx, fy, &finder_levels, &cfg.finder, &mut out, &mut shapes);
        }
    }
    if cfg.alignment.geometry == PatternGeometry::Rings {
        let ap = alignment_positions(layout.version);
        let na = ap.len();
        for i in 0..na {
            for j in 0..na {
                if (i == 0 && j == 0) || (i == 0 && j == na - 1) || (i == na - 1 && j == 0) {
                    continue;
                }
                let ax = if cfg.mirror { n - 1 - ap[i] } else { ap[i] };
                draw_rings(ax as f32 + 0.5, ap[j] as f32 + 0.5, &align_levels, &cfg.alignment, &mut out, &mut shapes);
            }
        }
    }

    let mut img = RgbaImage::new(wpx, wpx);
    for (p, o) in img.pixels_mut().zip(&out) {
        *p = Rgba([to_u8(o[0]), to_u8(o[1]), to_u8(o[2]), to_u8(o[3])]);
    }
    Ok(Rendered {
        image: img,
        base: has_pic.then_some(base),
        symbol,
        module_px: ms,
        quiet: q,
        qart: qstats,
        sacrificed_codewords: sacrificed,
        corrected_modules: corrected,
        shapes,
        width: wpx,
    })
}
