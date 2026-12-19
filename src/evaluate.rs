//! Scannability score: every built-in decoder × every simulated capture.

use crate::config::{LumaModel, Rgb};
use crate::decode::{decode, Decoder};
use crate::degrade::{apply, to_gray, Scenario};
use image::RgbaImage;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize)]
pub struct Scan {
    pub scenario: String,
    pub decoder: &'static str,
    pub ok: bool,
    /// decoded but with different text (should never happen; would indicate a bug)
    pub wrong: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Score {
    pub pass_rate: f32,
    pub per_decoder: BTreeMap<String, f32>,
    pub per_scenario: BTreeMap<String, f32>,
    pub scans: Vec<Scan>,
}

impl Score {
    /// every decoder passes at least `min` of the scenarios
    pub fn all_decoders_at_least(&self, min: f32) -> bool {
        self.per_decoder.values().all(|&v| v + 1e-6 >= min)
    }
    pub fn best_decoder_rate(&self) -> f32 {
        self.per_decoder.values().cloned().fold(0.0, f32::max)
    }
}

pub struct EvalOpts {
    pub decoders: Vec<Decoder>,
    pub scenarios: Vec<Scenario>,
    pub luma: LumaModel,
    /// what is behind transparent pixels
    pub backdrop: Rgb,
}

pub fn evaluate(img: &RgbaImage, module_px: f32, expected: &str, o: &EvalOpts) -> Score {
    let gray = to_gray(img, o.luma, o.backdrop);
    let jobs: Vec<(usize, Decoder)> = (0..o.scenarios.len()).flat_map(|s| o.decoders.iter().map(move |&d| (s, d))).collect();
    let degraded: Vec<_> = o.scenarios.par_iter().enumerate().map(|(i, s)| apply(&gray, &s.ops, module_px, 1234 + i as u64)).collect();
    let scans: Vec<Scan> = jobs
        .par_iter()
        .map(|&(s, d)| {
            let r = decode(&degraded[s], d);
            let ok = r.text.as_deref() == Some(expected);
            Scan { scenario: o.scenarios[s].name.clone(), decoder: d.name(), ok, wrong: r.text.is_some() && !ok }
        })
        .collect();
    let mut per_decoder: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    let mut per_scenario: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    for s in &scans {
        let e = per_decoder.entry(s.decoder.to_string()).or_default();
        e.0 += s.ok as u8 as f32;
        e.1 += 1.0;
        let e = per_scenario.entry(s.scenario.clone()).or_default();
        e.0 += s.ok as u8 as f32;
        e.1 += 1.0;
    }
    let pass = scans.iter().filter(|s| s.ok).count() as f32 / scans.len().max(1) as f32;
    Score {
        pass_rate: pass,
        per_decoder: per_decoder.into_iter().map(|(k, (a, b))| (k, a / b)).collect(),
        per_scenario: per_scenario.into_iter().map(|(k, (a, b))| (k, a / b)).collect(),
        scans,
    }
}
