//! Push a design to the limit: find the least visible settings that still meet a scan goal.
//!
//! Search (all monotone in practice, so bisection works):
//!  1. for each candidate core size, bisect a global contrast scale `g` on every margin
//!  2. with the best data settings, bisect the finder/alignment contrast separately
//!  3. keep the candidate with the smallest mean ΔE to the picture (or, without a picture,
//!     the smallest module contrast)

use crate::config::Config;
use crate::decode::Decoder;
use crate::degrade::Scenario;
use crate::evaluate::{evaluate, EvalOpts, Score};
use crate::metrics::{visual, Visual};
use crate::render::render_with_picture;
use anyhow::Result;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Goal {
    /// decoder name -> minimum fraction of scenarios it must read
    pub min_rate: BTreeMap<String, f32>,
    pub cores: Vec<f32>,
    pub steps: u32,
    pub tune_patterns: bool,
}

impl Default for Goal {
    fn default() -> Self {
        let mut m = BTreeMap::new();
        m.insert("zxing-cpp".to_string(), 0.85);
        Goal { min_rate: m, cores: vec![0.25, 0.33, 0.45, 0.6], steps: 7, tune_patterns: true }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Trial {
    pub core: f32,
    pub data_scale: f32,
    pub pattern_scale: f32,
    pub pass: bool,
    pub objective: f32,
    pub pass_rate: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Optimized {
    pub config: Config,
    pub score: Score,
    pub visual: Visual,
    pub trials: Vec<Trial>,
    pub met_goal: bool,
}

fn scaled(c: &Config, core: f32, g: f32, p: f32) -> Config {
    let mut c = c.clone();
    c.data.core = core;
    c.data.margin *= g;
    c.timing.margin *= g;
    c.format.margin *= g;
    c.finder.margin *= p;
    c.finder.module.margin *= p;
    c.alignment.margin *= p;
    c.alignment.module.margin *= p;
    c
}

fn passes(s: &Score, goal: &Goal) -> bool {
    goal.min_rate.iter().all(|(d, &m)| s.per_decoder.get(d).map_or(false, |&v| v + 1e-6 >= m))
}

pub fn optimize(base: &Config, picture: Option<&RgbaImage>, goal: &Goal, scenarios: &[Scenario]) -> Result<Optimized> {
    let decoders: Vec<Decoder> = Decoder::all();
    let eo = EvalOpts { decoders, scenarios: scenarios.to_vec(), luma: base.luma, backdrop: base.light };
    let mut trials = vec![];
    let run = |cfg: &Config, core: f32, g: f32, p: f32, trials: &mut Vec<Trial>| -> Result<(bool, f32, Score, Visual)> {
        let r = render_with_picture(cfg, None, picture)?;
        let s = evaluate(&r.image, r.module_px as f32, &cfg.text, &eo);
        let v = visual(&r);
        let obj = if r.base.is_some() { v.mean_delta_e } else { v.module_contrast * 100.0 };
        let ok = passes(&s, goal);
        trials.push(Trial { core, data_scale: g, pattern_scale: p, pass: ok, objective: obj, pass_rate: s.pass_rate });
        Ok((ok, obj, s, v))
    };
    let mut best: Option<(f32, Config, Score, Visual)> = None;
    for &core in &goal.cores {
        // stage 1: data contrast
        let (mut lo, mut hi) = (0.0f32, 2.5f32);
        let c_hi = scaled(base, core, hi, 1.0);
        let (ok, ..) = run(&c_hi, core, hi, 1.0, &mut trials)?;
        if !ok {
            continue;
        }
        for _ in 0..goal.steps {
            let mid = (lo + hi) / 2.0;
            let (ok, ..) = run(&scaled(base, core, mid, 1.0), core, mid, 1.0, &mut trials)?;
            if ok {
                hi = mid
            } else {
                lo = mid
            }
        }
        let g = hi;
        // stage 2: pattern contrast
        let mut p = 1.0f32;
        if goal.tune_patterns {
            let (mut plo, mut phi) = (0.0f32, 1.0f32);
            for _ in 0..goal.steps.min(6) {
                let mid = (plo + phi) / 2.0;
                let (ok, ..) = run(&scaled(base, core, g, mid), core, g, mid, &mut trials)?;
                if ok {
                    phi = mid
                } else {
                    plo = mid
                }
            }
            p = phi;
        }
        let cfg = scaled(base, core, g, p);
        let (ok, obj, s, v) = run(&cfg, core, g, p, &mut trials)?;
        if ok && best.as_ref().map_or(true, |b| obj < b.0) {
            best = Some((obj, cfg, s, v));
        }
    }
    match best {
        Some((_, config, score, visual)) => Ok(Optimized { config, score, visual, trials, met_goal: true }),
        None => {
            // nothing met the goal: return the strongest attempt so the caller sees how far off it is
            let cfg = scaled(base, *goal.cores.last().unwrap_or(&0.6), 2.5, 1.0);
            let r = render_with_picture(&cfg, None, picture)?;
            let score = evaluate(&r.image, r.module_px as f32, &cfg.text, &eo);
            Ok(Optimized { visual: visual(&r), config: cfg, score, trials, met_goal: false })
        }
    }
}
