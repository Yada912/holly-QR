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
    /// external decoder programs to include (their names can then appear in `min_rate`)
    pub external: Vec<crate::evaluate::External>,
}

impl Default for Goal {
    fn default() -> Self {
        let mut m = BTreeMap::new();
        m.insert("zxing-cpp".to_string(), 0.85);
        Goal { min_rate: m, cores: vec![0.25, 0.33, 0.45, 0.6], steps: 7, tune_patterns: true, external: vec![] }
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
    let cap = |m: f32| m.min(0.5);
    c.data.margin = cap(c.data.margin * g);
    c.timing.margin = cap(c.timing.margin * g);
    c.format.margin = cap(c.format.margin * g);
    c.finder.margin = cap(c.finder.margin * p);
    c.finder.module.margin = cap(c.finder.module.margin * p);
    c.alignment.margin = cap(c.alignment.margin * p);
    c.alignment.module.margin = cap(c.alignment.module.margin * p);
    c
}

fn passes(s: &Score, goal: &Goal) -> bool {
    goal.min_rate.iter().all(|(d, &m)| s.per_decoder.get(d).map_or(false, |&v| v + 1e-6 >= m))
}

pub fn optimize(base: &Config, picture: Option<&RgbaImage>, goal: &Goal, scenarios: &[Scenario]) -> Result<Optimized> {
    let decoders: Vec<Decoder> = Decoder::all();
    let eo = EvalOpts { external: goal.external.clone(), decoders, scenarios: scenarios.to_vec(), luma: base.luma, backdrop: base.light };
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
    let mut fallback: Option<(f32, Config)> = None;
    for &core in &goal.cores {
        // stage 1: data contrast
        let (mut lo, mut hi) = (0.0f32, 2.5f32);
        // patterns start strong so the data search is not limited by them
        let p_hi = 3.0f32;
        let c_hi = scaled(base, core, hi, p_hi);
        let (ok, _, s_hi, _) = run(&c_hi, core, hi, p_hi, &mut trials)?;
        if fallback.as_ref().map_or(true, |f: &(f32, Config)| s_hi.pass_rate > f.0) {
            fallback = Some((s_hi.pass_rate, c_hi.clone()));
        }
        if !ok {
            continue;
        }
        for _ in 0..goal.steps {
            let mid = (lo + hi) / 2.0;
            let (ok, ..) = run(&scaled(base, core, mid, p_hi), core, mid, p_hi, &mut trials)?;
            if ok {
                hi = mid
            } else {
                lo = mid
            }
        }
        let g = hi;
        // stage 2: pattern contrast
        let mut p = p_hi;
        if goal.tune_patterns {
            let (mut plo, mut phi) = (0.0f32, p_hi);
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
            // nothing met the goal: return the attempt that scanned best so the caller sees how far off it is
            let cfg = fallback.map(|f| f.1).unwrap_or_else(|| base.clone());
            let r = render_with_picture(&cfg, None, picture)?;
            let score = evaluate(&r.image, r.module_px as f32, &cfg.text, &eo);
            Ok(Optimized { visual: visual(&r), config: cfg, score, trials, met_goal: false })
        }
    }
}
