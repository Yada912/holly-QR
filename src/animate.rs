//! Light exploration of the time axis: complementary-frame flicker (temporal psychovisual
//! modulation, cf. InFrame 2014 / HiLight 2015). Frame A carries the code, frame B carries its
//! luminance complement, so the *average* a human integrates is the plain picture while a camera
//! with a short exposure sees one frame. Needs a >=100 Hz display to be invisible; a GIF can
//! only demonstrate the idea (browsers clamp GIF frame delays to >= 20 ms).

use crate::api::{config_from, Output};
use crate::decode::{decode_all, Decoder};
use crate::degrade::to_gray;
use crate::render::render_with_picture;
use anyhow::{anyhow, Result};
use image::{Delay, Frame, Rgba, RgbaImage};
use serde_json::{json, Value};

pub fn animate(p: &Value) -> Result<Output> {
    let cfg = config_from(p)?;
    if cfg.image.is_none() {
        return Err(anyhow!("animate needs an image (the frames average back to it)"));
    }
    let r = render_with_picture(&cfg, None, None)?;
    let base = r.base.clone().unwrap();
    let a = r.image.clone();
    let mut b = RgbaImage::new(a.width(), a.height());
    for ((pb, pa), p0) in b.pixels_mut().zip(a.pixels()).zip(base.pixels()) {
        let mut c = [0u8; 4];
        for i in 0..3 {
            c[i] = (2 * p0[i] as i32 - pa[i] as i32).clamp(0, 255) as u8;
        }
        c[3] = 255;
        *pb = Rgba(c);
    }
    let mut avg = RgbaImage::new(a.width(), a.height());
    for ((o, pa), pb) in avg.pixels_mut().zip(a.pixels()).zip(b.pixels()) {
        *o = Rgba([((pa[0] as u16 + pb[0] as u16) / 2) as u8, ((pa[1] as u16 + pb[1] as u16) / 2) as u8, ((pa[2] as u16 + pb[2] as u16) / 2) as u8, 255]);
    }
    let ds = Decoder::all();
    let g = |im: &RgbaImage| decode_all(&to_gray(im, cfg.luma, cfg.light), &ds);
    // residual visibility of the average frame vs picture
    let mut de = 0.0f32;
    for (x, y) in avg.pixels().zip(base.pixels()) {
        de += crate::color::delta_e(crate::color::px3(x), crate::color::px3(y));
    }
    de /= (avg.width() * avg.height()) as f32;
    let mut files = vec![];
    if let Some(out) = p.get("out").and_then(|v| v.as_str()) {
        let path = std::path::Path::new(out);
        let f = std::fs::File::create(path)?;
        let mut enc = image::codecs::gif::GifEncoder::new_with_speed(f, 10);
        enc.set_repeat(image::codecs::gif::Repeat::Infinite)?;
        let delay = Delay::from_numer_denom_ms(p.get("frame_ms").and_then(|v| v.as_u64()).unwrap_or(20) as u32, 1);
        enc.encode_frames(vec![Frame::from_parts(a.clone(), 0, 0, delay), Frame::from_parts(b.clone(), 0, 0, delay)])?;
        files.push(out.to_string());
        for (suffix, im) in [("a", &a), ("b", &b), ("avg", &avg)] {
            let fp = path.with_file_name(format!("{}_{suffix}.png", path.file_stem().unwrap().to_string_lossy()));
            im.save(&fp)?;
            files.push(fp.display().to_string());
        }
    }
    Ok(Output {
        json: json!({ "files": files, "frame_a": g(&a), "frame_b_complement": g(&b), "average_seen_by_eye": g(&avg), "average_mean_delta_e": de }),
        png: None,
    })
}
