//! Named starting points, one per technique studied in the paper. Each is a JSON patch on
//! `Config::default()`, so they compose with user settings.

use serde_json::{json, Value};

pub fn all() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        ("classic", "Plain ISO QR code: square modules, full contrast. Baseline.",
            json!({"qart": false, "data": {"core": 1.0, "color": "ink", "feather": 0.0}, "timing": {"core": 1.0, "color": "ink", "feather": 0.0}, "format": {"core": 1.0, "color": "ink", "feather": 0.0}, "finder": {"color": "ink"}, "alignment": {"color": "ink"}, "quiet": "solid"})),
        ("dots", "Round dots + round eyes; same data, less grid-like.",
            json!({"qart": false, "data": {"core": 0.7, "shape": "circle", "color": "ink"}, "timing": {"core": 0.7, "shape": "circle", "color": "ink"}, "format": {"core": 0.7, "shape": "circle", "color": "ink"}, "finder": {"shape": "circle", "color": "ink"}, "alignment": {"shape": "circle", "color": "ink"}, "quiet": "solid"})),
        ("low-contrast", "Grey-on-grey ink: tests how little contrast scanners need.",
            json!({"qart": false, "dark": "#8a8a8a", "light": "#b4b4b4", "data": {"core": 1.0, "color": "ink"}, "timing": {"core": 1.0, "color": "ink"}, "format": {"core": 1.0, "color": "ink"}, "finder": {"color": "ink"}, "alignment": {"color": "ink"}, "quiet": "solid"})),
        ("halftone", "Chu et al. 2013 style: only a centre sub-module carries the bit, the rest is picture.",
            json!({"qart": true, "data": {"core": 0.34, "feather": 0.0, "color": "ink"}, "timing": {"core": 0.34, "color": "ink"}, "format": {"core": 0.34, "color": "ink"}, "finder": {"color": "ink"}, "alignment": {"color": "ink"}})),
        ("qart", "Cox 2012: free padding bits chosen so the modules themselves draw the picture (binary look).",
            json!({"qart": true, "data": {"core": 1.0, "color": "ink", "feather": 0.0}, "timing": {"core": 1.0, "color": "ink"}, "format": {"core": 1.0, "color": "ink"}, "finder": {"color": "ink"}, "alignment": {"color": "ink"}, "quiet": "solid", "min_version": 6})),
        ("luminance", "Garateguy et al. 2014 style: keep the picture's colours, move only luminance at module centres.",
            json!({"qart": true, "data": {"core": 0.45, "color": "keep", "margin": 0.18}, "finder": {"color": "keep"}, "alignment": {"color": "keep"}})),
        ("ghost", "Everything combined and tuned for least visibility: QArt + hue-preserving minimal cores + disguised round eyes + lowered finder contrast. Run `optimize` on it.",
            json!({"qart": true, "ecc": "H", "data": {"core": 0.33, "shape": "circle", "color": "keep", "margin": 0.12, "feather": 0.08}, "timing": {"core": 0.33, "shape": "circle", "margin": 0.12}, "format": {"core": 0.33, "shape": "circle", "margin": 0.14}, "finder": {"shape": "circle", "color": "keep", "margin": 0.2}, "alignment": {"shape": "circle", "color": "keep", "margin": 0.15}, "quiet_lighten": 0.0})),
        ("overlay", "Transparent PNG: only the minimal ink is drawn, to place over a print or video.",
            json!({"transparent": true, "qart": false, "data": {"core": 0.33, "shape": "circle", "color": "ink"}, "timing": {"core": 0.33, "shape": "circle", "color": "ink"}, "format": {"core": 0.33, "shape": "circle", "color": "ink"}, "finder": {"shape": "circle", "color": "ink"}, "alignment": {"shape": "circle", "color": "ink"}, "quiet": "transparent"})),
    ]
}

pub fn get(name: &str) -> Option<Value> {
    all().into_iter().find(|p| p.0 == name).map(|p| p.2)
}
