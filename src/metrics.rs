//! How much does the result still look like a QR code / differ from the picture?

use crate::color::*;
use crate::render::{box_mean, Rendered};
use serde::Serialize;

#[derive(Clone, Debug, Serialize, Default)]
pub struct Visual {
    /// mean CIELAB ΔE76 between output and the original picture over the code area (0 = identical)
    pub mean_delta_e: f32,
    pub p95_delta_e: f32,
    /// fraction of code-area pixels changed by more than ΔE 3 (roughly "noticeable")
    pub changed_area: f32,
    /// structural similarity of the luminance (1 = identical)
    pub ssim: f32,
    /// fraction of code-area pixels that are near pure black or white (QR "look")
    pub binarity: f32,
    /// RMS luminance contrast between modules sampled at centres (how strongly the grid reads)
    pub module_contrast: f32,
}

pub fn visual(r: &Rendered) -> Visual {
    let w = r.width as usize;
    let lo = (r.quiet * r.module_px) as usize;
    let hi = w - lo;
    let out: Vec<[f32; 3]> = r
        .image
        .pixels()
        .map(|p| {
            let a = p[3] as f32 / 255.0;
            [p[0] as f32 / 255.0 * a + (1.0 - a), p[1] as f32 / 255.0 * a + (1.0 - a), p[2] as f32 / 255.0 * a + (1.0 - a)]
        })
        .collect();
    let mut v = Visual::default();
    let mut bin = 0usize;
    let mut cnt = 0usize;
    for y in lo..hi {
        for x in lo..hi {
            let yv = luma(out[y * w + x], crate::config::LumaModel::Bt709);
            if !(0.12..=0.88).contains(&yv) {
                bin += 1;
            }
            cnt += 1;
        }
    }
    v.binarity = bin as f32 / cnt.max(1) as f32;
    // module-centre contrast
    let n = r.symbol.size();
    let ms = r.module_px as usize;
    let mut s = Vec::with_capacity(n * n);
    for my in 0..n {
        for mx in 0..n {
            let cx = lo + mx * ms + ms / 2;
            let cy = lo + my * ms + ms / 2;
            s.push(luma(out[cy * w + cx], crate::config::LumaModel::Bt709));
        }
    }
    let mean = s.iter().sum::<f32>() / s.len() as f32;
    v.module_contrast = (s.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / s.len() as f32).sqrt();
    let Some(base) = &r.base else {
        v.ssim = f32::NAN;
        v.mean_delta_e = f32::NAN;
        v.p95_delta_e = f32::NAN;
        v.changed_area = f32::NAN;
        return v;
    };
    let basef: Vec<[f32; 3]> = base.pixels().map(px3).collect();
    let mut des = Vec::with_capacity(cnt);
    for y in lo..hi {
        for x in lo..hi {
            des.push(delta_e(out[y * w + x], basef[y * w + x]));
        }
    }
    v.mean_delta_e = des.iter().sum::<f32>() / des.len() as f32;
    v.changed_area = des.iter().filter(|&&d| d > 3.0).count() as f32 / des.len() as f32;
    let mut sorted = des.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.p95_delta_e = sorted[(sorted.len() as f32 * 0.95) as usize];
    // SSIM (box window 7px) on luma
    let ya: Vec<f32> = out.iter().map(|c| luma(*c, crate::config::LumaModel::Bt709)).collect();
    let yb: Vec<f32> = basef.iter().map(|c| luma(*c, crate::config::LumaModel::Bt709)).collect();
    let rad = 3;
    let ma = box_mean(&ya, w, w, rad);
    let mb = box_mean(&yb, w, w, rad);
    let aa: Vec<f32> = ya.iter().map(|x| x * x).collect();
    let bb: Vec<f32> = yb.iter().map(|x| x * x).collect();
    let ab: Vec<f32> = ya.iter().zip(&yb).map(|(x, y)| x * y).collect();
    let (saa, sbb, sab) = (box_mean(&aa, w, w, rad), box_mean(&bb, w, w, rad), box_mean(&ab, w, w, rad));
    let (c1, c2) = (0.01f32.powi(2), 0.03f32.powi(2));
    let mut tot = 0.0;
    for y in lo..hi {
        for x in lo..hi {
            let i = y * w + x;
            let (mx, my) = (ma[i], mb[i]);
            let vx = (saa[i] - mx * mx).max(0.0);
            let vy = (sbb[i] - my * my).max(0.0);
            let cxy = sab[i] - mx * my;
            tot += ((2.0 * mx * my + c1) * (2.0 * cxy + c2)) / ((mx * mx + my * my + c1) * (vx + vy + c2));
        }
    }
    v.ssim = tot / cnt as f32;
    v
}
