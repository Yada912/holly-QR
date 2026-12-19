//! SVG export: the (toned) picture as an embedded PNG plus every correction as a vector shape.
//! With `fill: flat` the raster output and the SVG are the same design.

use crate::render::{Painted, Prim, Rendered};
use base64::Engine;
use std::fmt::Write;

pub fn png_bytes(img: &image::RgbaImage) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(vec![]);
    img.write_to(&mut buf, image::ImageFormat::Png).expect("png encode");
    buf.into_inner()
}

pub fn to_svg(r: &Rendered, transparent: bool) -> String {
    let w = r.width;
    let mut s = String::new();
    let _ = write!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{w}" viewBox="0 0 {w} {w}" shape-rendering="geometricPrecision">"#);
    if let (Some(base), false) = (&r.base, transparent) {
        let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes(base));
        let _ = write!(s, r#"<image x="0" y="0" width="{w}" height="{w}" xlink:href="data:image/png;base64,{b64}"/>"#);
    }
    s.push_str("<g stroke=\"none\">");
    for Painted { prim, color, alpha } in &r.shapes {
        let fill = format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]);
        let op = if *alpha < 1.0 { format!(" fill-opacity=\"{alpha:.3}\"") } else { String::new() };
        match prim {
            Prim::Rect { x, y, w, h, rx } => {
                let _ = write!(s, r#"<rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="{rx:.2}" fill="{fill}"{op}/>"#);
            }
            Prim::Circle { cx, cy, r } => {
                let _ = write!(s, r#"<circle cx="{cx:.2}" cy="{cy:.2}" r="{r:.2}" fill="{fill}"{op}/>"#);
            }
            Prim::Diamond { cx, cy, r } => {
                let _ = write!(s, r#"<path d="M{:.2} {cy:.2}L{cx:.2} {:.2}L{:.2} {cy:.2}L{cx:.2} {:.2}Z" fill="{fill}"{op}/>"#, cx - r, cy - r, cx + r, cy + r);
            }
        }
    }
    s.push_str("</g></svg>");
    s
}
