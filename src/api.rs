//! One JSON-in / JSON-out API shared by the CLI and the MCP server, so agents and humans get
//! exactly the same features.

use crate::config::{merge, Config};
use crate::decode::{decode_all, Decoder};
use crate::degrade::{self, Scenario};
use crate::evaluate::{evaluate, EvalOpts};
use crate::metrics::visual;
use crate::optimize::{optimize, Goal};
use crate::qr::{self, Ecc};
use crate::render::{render_with_picture, Rendered};
use crate::{presets, svg};
use anyhow::{anyhow, bail, Result};
use base64::Engine;
use serde_json::{json, Value};

pub struct Output {
    pub json: Value,
    /// PNG to hand back inline (MCP image content)
    pub png: Option<Vec<u8>>,
}

fn s<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

/// Build a config from {preset, config:{..}} plus any loose config keys at top level.
pub fn config_from(p: &Value) -> Result<Config> {
    let mut v = serde_json::to_value(Config::default())?;
    if let Some(name) = s(p, "preset") {
        merge(&mut v, &presets::get(name).ok_or_else(|| anyhow!("unknown preset '{name}' (see `presets`)"))?);
    }
    if let Some(Value::Object(o)) = p.get("config") {
        merge(&mut v, &Value::Object(o.clone()));
    }
    if let Value::Object(o) = p {
        let known = ["preset", "config", "out", "verify", "scenarios", "return_image", "goal", "path", "decoders", "module_px_capture", "backdrop", "svg"];
        let cfg_keys: Vec<String> = serde_json::to_value(Config::default())?.as_object().unwrap().keys().cloned().collect();
        for (k, val) in o {
            if !known.contains(&k.as_str()) && cfg_keys.contains(k) {
                merge(&mut v, &json!({ k: val }));
            }
        }
    }
    Ok(serde_json::from_value(v)?)
}

pub fn scenarios_from(p: &Value) -> Result<Vec<Scenario>> {
    Ok(match p.get("scenarios") {
        None => degrade::standard(),
        Some(Value::String(x)) if x == "standard" => degrade::standard(),
        Some(Value::String(x)) if x == "harsh" => degrade::harsh(),
        Some(Value::String(x)) if x == "clean" => vec![degrade::standard().remove(0)],
        Some(Value::String(x)) if x == "near" => degrade::near(),
        Some(v @ Value::Array(_)) => serde_json::from_value(v.clone())?,
        Some(x) => bail!("scenarios must be 'standard', 'near', 'harsh', 'clean' or a list, got {x}"),
    })
}

fn write_outputs(r: &Rendered, cfg: &Config, out: Option<&str>, want_svg: bool) -> Result<Vec<String>> {
    let mut files = vec![];
    if let Some(out) = out {
        let path = std::path::Path::new(out);
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)?;
            }
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
        if ext == "svg" {
            std::fs::write(path, svg::to_svg(r, cfg.transparent))?;
            files.push(out.to_string());
        } else {
            r.image.save(path)?;
            files.push(out.to_string());
            if want_svg {
                let sp = path.with_extension("svg");
                std::fs::write(&sp, svg::to_svg(r, cfg.transparent))?;
                files.push(sp.display().to_string());
            }
        }
    }
    Ok(files)
}

pub fn generate(p: &Value) -> Result<Output> {
    let cfg = config_from(p)?;
    let r = render_with_picture(&cfg, None, None)?;
    let files = write_outputs(&r, &cfg, s(p, "out"), p.get("svg").and_then(|v| v.as_bool()).unwrap_or(false))?;
    let mut j = json!({ "symbol": r.report(), "visual": visual(&r), "files": files });
    if p.get("verify").and_then(|v| v.as_bool()).unwrap_or(true) {
        let eo = EvalOpts { external: vec![], decoders: Decoder::all(), scenarios: scenarios_from(p)?, luma: cfg.luma, backdrop: cfg.light };
        let sc = evaluate(&r.image, r.module_px as f32, &cfg.text, &eo);
        j["scan"] = json!({ "pass_rate": sc.pass_rate, "per_decoder": sc.per_decoder, "per_scenario": sc.per_scenario });
    }
    let png = p.get("return_image").and_then(|v| v.as_bool()).unwrap_or(false).then(|| svg::png_bytes(&r.image));
    Ok(Output { json: j, png })
}

pub fn optimize_api(p: &Value) -> Result<Output> {
    let cfg = config_from(p)?;
    let goal: Goal = match p.get("goal") {
        Some(g) => {
            let mut base = serde_json::to_value(Goal::default())?;
            merge(&mut base, g);
            serde_json::from_value(base)?
        }
        None => Goal::default(),
    };
    let pic = match &cfg.image {
        Some(path) if !path.is_empty() => Some(image::open(path).map_err(|e| anyhow!("cannot open {path}: {e}"))?.to_rgba8()),
        _ => None,
    };
    let o = optimize(&cfg, pic.as_ref(), &goal, &scenarios_from(p)?)?;
    let r = render_with_picture(&o.config, None, pic.as_ref())?;
    let files = write_outputs(&r, &o.config, s(p, "out"), p.get("svg").and_then(|v| v.as_bool()).unwrap_or(false))?;
    let j = json!({
        "met_goal": o.met_goal, "visual": o.visual, "files": files, "symbol": r.report(),
        "scan": { "pass_rate": o.score.pass_rate, "per_decoder": o.score.per_decoder, "per_scenario": o.score.per_scenario },
        "config": o.config, "trials": o.trials.len(),
    });
    let png = p.get("return_image").and_then(|v| v.as_bool()).unwrap_or(false).then(|| svg::png_bytes(&r.image));
    Ok(Output { json: j, png })
}

fn load_image(p: &Value) -> Result<image::RgbaImage> {
    let path = s(p, "path").ok_or_else(|| anyhow!("'path' is required"))?;
    Ok(image::open(path).map_err(|e| anyhow!("cannot open {path}: {e}"))?.to_rgba8())
}

pub fn decode_api(p: &Value) -> Result<Output> {
    let img = load_image(p)?;
    let bg = crate::config::Rgb::parse(s(p, "backdrop").unwrap_or("#ffffff")).unwrap_or(crate::config::Rgb(255, 255, 255));
    let mut out = vec![];
    for (name, model) in [("bt601", crate::config::LumaModel::Bt601), ("zxing", crate::config::LumaModel::Zxing)] {
        let g = degrade::to_gray(&img, model, bg);
        out.push(json!({ "luma": name, "results": decode_all(&g, &Decoder::all()) }));
    }
    Ok(Output { json: json!(out), png: None })
}

pub fn evaluate_api(p: &Value) -> Result<Output> {
    let img = load_image(p)?;
    let text = s(p, "text").ok_or_else(|| anyhow!("'text' (expected payload) is required"))?;
    let mpx = match p.get("module_px_capture").and_then(|v| v.as_f64()) {
        Some(v) => v as f32,
        None => {
            // estimate from the smallest version that holds the text
            let v = qr::plan_data(text, qr::ModeChoice::Auto, Ecc::L, 1, 40).map(|d| d.version).unwrap_or(4);
            img.width() as f32 / (qr::size_of(v) as f32 + 8.0)
        }
    };
    let bg = crate::config::Rgb::parse(s(p, "backdrop").unwrap_or("#ffffff")).unwrap_or(crate::config::Rgb(255, 255, 255));
    let eo = EvalOpts { external: vec![], decoders: Decoder::all(), scenarios: scenarios_from(p)?, luma: crate::config::LumaModel::Bt601, backdrop: bg };
    let sc = evaluate(&img, mpx, text, &eo);
    Ok(Output { json: serde_json::to_value(sc)?, png: None })
}

/// Write what the decoder would see under each scenario (to inspect failures).
pub fn simulate_api(p: &Value) -> Result<Output> {
    let img = load_image(p)?;
    let mpx = p.get("module_px_capture").and_then(|v| v.as_f64()).ok_or_else(|| anyhow!("'module_px_capture' is required"))? as f32;
    let out = s(p, "out").ok_or_else(|| anyhow!("'out' (directory) is required"))?;
    std::fs::create_dir_all(out)?;
    let g = degrade::to_gray(&img, crate::config::LumaModel::Bt601, crate::config::Rgb(255, 255, 255));
    let mut files = vec![];
    for (i, sc) in scenarios_from(p)?.iter().enumerate() {
        let d = degrade::apply(&g, &sc.ops, mpx, 1234 + i as u64);
        let f = format!("{out}/{}.png", sc.name);
        d.save(&f)?;
        files.push(json!({"scenario": sc.name, "file": f, "decoded": decode_all(&d, &Decoder::all())}));
    }
    Ok(Output { json: json!(files), png: None })
}

pub fn capacity(p: &Value) -> Result<Output> {
    let text = s(p, "text").ok_or_else(|| anyhow!("'text' is required"))?;
    let mut rows = vec![];
    for ecc in Ecc::all() {
        if let Some(plan) = qr::plan_data(text, qr::ModeChoice::Auto, ecc, 1, 40) {
            let mut free = vec![];
            for v in [plan.version, plan.version + 2, plan.version + 5, 10, 15, 20, 25] {
                if v > 40 || v < plan.version {
                    continue;
                }
                if let Some(pl) = qr::plan_data(text, qr::ModeChoice::Auto, ecc, v, v) {
                    free.push(json!({ "version": v, "modules": qr::size_of(v), "free_bits": (pl.data.len() - pl.fixed) * 8,
                        "correctable_codewords_per_block": qr::ecc_per_block(v, ecc) / 2, "blocks": qr::num_blocks(v, ecc) }));
                }
            }
            rows.push(json!({ "ecc": ecc, "min_version": plan.version, "options": free }));
        }
    }
    Ok(Output { json: json!(rows), png: None })
}

pub fn presets_api() -> Output {
    let v: Vec<Value> = presets::all().into_iter().map(|(n, d, c)| json!({"name": n, "description": d, "patch": c})).collect();
    Output { json: json!(v), png: None }
}

pub fn schema_api() -> Output {
    Output { json: json!({ "default_config": Config::default(), "goal_default": Goal::default(), "scenarios_standard": degrade::standard() }), png: None }
}

pub fn png_b64(png: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(png)
}

pub fn dispatch(cmd: &str, p: &Value) -> Result<Output> {
    match cmd {
        "generate" => generate(p),
        "optimize" => optimize_api(p),
        "decode" => decode_api(p),
        "evaluate" => evaluate_api(p),
        "capacity" => capacity(p),
        "presets" => Ok(presets_api()),
        "schema" => Ok(schema_api()),
        "animate" => crate::animate::animate(p),
        "simulate" => simulate_api(p),
        _ => bail!("unknown command '{cmd}'"),
    }
}
