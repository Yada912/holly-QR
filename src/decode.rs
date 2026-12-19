//! Decoders built into the executable. Each one represents a different family of scanner design:
//! - `zxing-cpp`: the most capable open-source reader (used by many Android/desktop apps)
//! - `rxing`:     Rust port of Java ZXing (classic Android "Barcode Scanner" lineage)
//! - `rqrr`:      Rust port of quirc (finder flood-fill + timing-pattern grid estimation)
//! External, higher-end readers (WeChat CNN, OpenCV, ZBar) live in `research/harness`.

use image::GrayImage;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum Decoder {
    ZxingCpp,
    Rxing,
    Rqrr,
}

impl Decoder {
    pub fn all() -> Vec<Decoder> {
        let mut v = vec![];
        #[cfg(feature = "zxing")]
        v.push(Decoder::ZxingCpp);
        v.push(Decoder::Rxing);
        v.push(Decoder::Rqrr);
        v
    }
    pub fn name(self) -> &'static str {
        match self {
            Decoder::ZxingCpp => "zxing-cpp",
            Decoder::Rxing => "rxing",
            Decoder::Rqrr => "rqrr",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DecodeResult {
    pub decoder: &'static str,
    pub text: Option<String>,
    pub error: Option<String>,
}

pub fn decode(img: &GrayImage, d: Decoder) -> DecodeResult {
    let r: Result<String, String> = match d {
        Decoder::Rqrr => {
            let mut p = rqrr::PreparedImage::prepare(img.clone());
            let grids = p.detect_grids();
            if grids.is_empty() {
                Err("no grid found".into())
            } else {
                let mut last = Err("decode failed".to_string());
                for g in grids {
                    match g.decode() {
                        Ok((_, s)) => {
                            last = Ok(s);
                            break;
                        }
                        Err(e) => last = Err(format!("{e:?}")),
                    }
                }
                last
            }
        }
        Decoder::Rxing => {
            let mut hints = rxing::DecodeHints::default().with(rxing::DecodeHintValue::TryHarder(true));
            rxing::helpers::detect_in_luma_with_hints(
                img.as_raw().clone(),
                img.width(),
                img.height(),
                Some(rxing::BarcodeFormat::QR_CODE),
                &mut hints,
            )
            .map(|r| r.getText().to_string())
            .map_err(|e| e.to_string())
        }
        #[cfg(feature = "zxing")]
        Decoder::ZxingCpp => {
            use zxingcpp::{BarcodeFormat, ImageFormat, ImageView};
            match ImageView::from_slice(img.as_raw(), img.width(), img.height(), ImageFormat::Lum) {
                Err(e) => Err(e.to_string()),
                Ok(iv) => match zxingcpp::read().formats(BarcodeFormat::QRCode).try_harder(true).try_invert(true).from(iv) {
                    Ok(v) => v.into_iter().next().map(|b| b.text()).ok_or_else(|| "not found".into()),
                    Err(e) => Err(e.to_string()),
                },
            }
        }
        #[cfg(not(feature = "zxing"))]
        Decoder::ZxingCpp => Err("built without zxing-cpp".into()),
    };
    match r {
        Ok(t) => DecodeResult { decoder: d.name(), text: Some(t), error: None },
        Err(e) => DecodeResult { decoder: d.name(), text: None, error: Some(e) },
    }
}

pub fn decode_all(img: &GrayImage, ds: &[Decoder]) -> Vec<DecodeResult> {
    ds.iter().map(|&d| decode(img, d)).collect()
}
