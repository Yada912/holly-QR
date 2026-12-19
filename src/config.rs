//! Every knob of the generator. All fields have defaults, so any JSON subset is a valid config
//! (that is how both the CLI `--json` flag and the MCP tools take parameters).

use crate::qr::{Ecc, ModeChoice};
use serde::{Deserialize, Serialize};

/// Colour; JSON accepts "#rrggbb" or [r, g, b].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);
impl Serialize for Rgb {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2))
    }
}
impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        match &v {
            serde_json::Value::String(s) => Rgb::parse(s).ok_or_else(|| serde::de::Error::custom("bad colour")),
            serde_json::Value::Array(a) if a.len() == 3 => {
                let c: Vec<u8> = a.iter().map(|x| x.as_u64().unwrap_or(0).min(255) as u8).collect();
                Ok(Rgb(c[0], c[1], c[2]))
            }
            _ => Err(serde::de::Error::custom("colour must be \"#rrggbb\" or [r,g,b]")),
        }
    }
}
impl Rgb {
    pub fn parse(s: &str) -> Option<Rgb> {
        let s = s.trim_start_matches('#');
        if s.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Stretch,
}

/// Which grey conversion the scanner is assumed to use. They differ mainly in blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LumaModel {
    /// ITU-R BT.601 (OpenCV, ZBar, zxing-cpp): 0.299R + 0.587G + 0.114B
    #[default]
    Bt601,
    /// Java ZXing / rxing RGBLuminanceSource: (R + 2G + B) / 4
    Zxing,
    /// BT.709 (closest to human luminance)
    Bt709,
    /// worst case over all models (robust)
    Worst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Square,
    Circle,
    Diamond,
    Rounded,
}

/// How the colour that encodes a bit is produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColorMode {
    /// keep the picture's hue/chroma, move only its luminance just past the threshold (least visible)
    #[default]
    Keep,
    /// paint the `dark`/`light` ink colours
    Ink,
    /// keep only luminance of the picture (grey)
    Gray,
}

/// How a corrected area is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    /// per pixel: only pixels on the wrong side of the target move (smallest change)
    #[default]
    PerPixel,
    /// one flat colour per module core (identical to the SVG output)
    Flat,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModuleStyle {
    /// draw this role at all (false = leave the picture untouched there)
    pub enabled: bool,
    pub shape: Shape,
    /// side of the corrected core as a fraction of the module (decoders sample near the centre)
    pub core: f32,
    /// soft edge width, fraction of module
    pub feather: f32,
    /// luminance distance from the estimated threshold the core is pushed to (0..0.5, sRGB luma units)
    pub margin: f32,
    pub color: ColorMode,
}

impl Default for ModuleStyle {
    fn default() -> Self {
        ModuleStyle { enabled: true, shape: Shape::Square, core: 0.4, feather: 0.05, margin: 0.18, color: ColorMode::Keep }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PatternGeometry {
    /// concentric rings drawn as continuous shapes (keeps the 1:1:3:1:1 run ratio on any scan line)
    #[default]
    Rings,
    /// treat finder/alignment modules like data modules (core-only). Breaks run-length finders.
    Modules,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PatternStyle {
    pub geometry: PatternGeometry,
    /// ring shape: square = classic, circle = round eye, rounded = superellipse, diamond
    pub shape: Shape,
    /// contrast margin (like ModuleStyle.margin)
    pub margin: f32,
    pub color: ColorMode,
    /// for geometry=modules
    pub module: ModuleStyle,
    /// also draw the white separator/inner ring (false = let the picture show through)
    pub draw_light: bool,
}

impl Default for PatternStyle {
    fn default() -> Self {
        PatternStyle {
            geometry: PatternGeometry::Rings,
            shape: Shape::Square,
            margin: 0.3,
            color: ColorMode::Keep,
            module: ModuleStyle { core: 0.6, margin: 0.3, ..Default::default() },
            draw_light: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QuietMode {
    /// picture continues into the quiet zone, lightened by `quiet_lighten`
    #[default]
    Image,
    /// flat `light` colour
    Solid,
    /// fully transparent
    Transparent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    // ---- payload
    pub text: String,
    pub mode: ModeChoice,
    pub ecc: Ecc,
    pub min_version: u8,
    pub max_version: u8,
    /// None = choose automatically (best picture agreement when an image is used, ISO penalty otherwise)
    pub mask: Option<u8>,
    /// steer the free padding bits so the code already resembles the picture (Cox's QArt)
    pub qart: bool,
    // ---- canvas
    pub module_px: u32,
    pub quiet_zone: u32,
    pub image: Option<String>,
    pub fit: Fit,
    pub dark: Rgb,
    pub light: Rgb,
    /// RGBA overlay: only corrections are drawn, everything else alpha = 0
    pub transparent: bool,
    /// picture pre-tone: contrast multiplier around mid-grey (<1 gives the code headroom)
    pub contrast: f32,
    pub brightness: f32,
    pub luma: LumaModel,
    pub fill: Fill,
    // ---- per role
    pub data: ModuleStyle,
    pub finder: PatternStyle,
    pub alignment: PatternStyle,
    pub timing: ModuleStyle,
    /// format + version info + dark module
    pub format: ModuleStyle,
    pub quiet: QuietMode,
    /// 0..1: how much the quiet zone is pushed toward `light` (Image mode)
    pub quiet_lighten: f32,
    /// window (in modules) used to estimate the scanner's local threshold
    pub threshold_window: f32,
    /// render passes; >1 re-targets corrections against the finished image's local threshold
    pub threshold_passes: u32,
    /// 0..1 of each block's correction capacity spent on leaving the most expensive codewords uncorrected
    pub error_budget: f32,
    /// swap dark/light (inverted codes; only some scanners try this)
    pub invert: bool,
    /// mirror the symbol horizontally (only some scanners try this)
    pub mirror: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            text: "https://github.com/Yada912/holly-QR".into(),
            mode: ModeChoice::Auto,
            ecc: Ecc::M,
            min_version: 1,
            max_version: 40,
            mask: None,
            qart: true,
            module_px: 12,
            quiet_zone: 4,
            image: None,
            fit: Fit::Cover,
            dark: Rgb(0, 0, 0),
            light: Rgb(255, 255, 255),
            transparent: false,
            contrast: 1.0,
            brightness: 0.0,
            luma: LumaModel::Bt601,
            fill: Fill::PerPixel,
            data: ModuleStyle::default(),
            finder: PatternStyle::default(),
            alignment: PatternStyle { margin: 0.22, ..Default::default() },
            timing: ModuleStyle { core: 0.45, margin: 0.2, ..Default::default() },
            format: ModuleStyle { core: 0.5, margin: 0.22, ..Default::default() },
            quiet: QuietMode::Image,
            quiet_lighten: 0.0,
            threshold_window: 5.0,
            threshold_passes: 2,
            error_budget: 0.0,
            invert: false,
            mirror: false,
        }
    }
}

impl Config {
    /// Apply a JSON object on top of this config (deep merge).
    pub fn merged(&self, patch: &serde_json::Value) -> anyhow::Result<Config> {
        let mut base = serde_json::to_value(self)?;
        merge(&mut base, patch);
        Ok(serde_json::from_value(base)?)
    }
}

pub fn merge(a: &mut serde_json::Value, b: &serde_json::Value) {
    match (a, b) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
            for (k, v) in b {
                merge(a.entry(k.clone()).or_insert(serde_json::Value::Null), v);
            }
        }
        (a, b) => *a = b.clone(),
    }
}
