//! holly-qr: CLI + built-in MCP server in one portable executable.

const HELP: &str = r#"holly-qr — QR codes that do not look like QR codes (but still scan)

USAGE
  holly-qr <command> [--key value ...] [--json '{...}']
  holly-qr mcp                      run as an MCP server on stdio (for agents)

COMMANDS
  generate   render + score            e.g. --text https://x.y --image cat.jpg --preset ghost --out cat_qr.png --svg true
  optimize   push to the limit         e.g. --text https://x.y --image cat.jpg --preset ghost --out best.png
  decode     read an image             --path file.png
  evaluate   score any image           --path file.png --text https://x.y [--scenarios harsh]
  capacity   versions / free bits      --text https://x.y
  presets    list techniques
  schema     every knob with defaults
  animate    flicker exploration (GIF) --text .. --image .. --out flicker.gif

Values are parsed as JSON when possible (numbers, true/false, objects); dotted keys set nested
fields: --data.core 0.3 --finder.shape circle --ecc H. Output is JSON on stdout.
"#;

fn parse_args(args: &[String]) -> anyhow::Result<serde_json::Value> {
    let mut v = serde_json::json!({});
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let Some(key) = a.strip_prefix("--") else { anyhow::bail!("unexpected argument '{a}'") };
        let (key, val) = match key.split_once('=') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => {
                if i + 1 < args.len() && !args[i + 1].starts_with("--") {
                    i += 1;
                    (key.to_string(), args[i].clone())
                } else {
                    (key.to_string(), "true".to_string())
                }
            }
        };
        let parsed: serde_json::Value = serde_json::from_str(&val).unwrap_or(serde_json::Value::String(val));
        if key == "json" {
            hqr::config::merge(&mut v, &parsed);
        } else {
            let mut patch = parsed;
            for part in key.rsplit('.') {
                patch = serde_json::json!({ part: patch });
            }
            hqr::config::merge(&mut v, &patch);
        }
        i += 1;
    }
    Ok(v)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let code = match cmd {
        "help" | "-h" | "--help" => {
            print!("{HELP}");
            0
        }
        "--version" | "version" => {
            println!("holly-qr {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "mcp" | "--mcp" => match hqr::mcp::serve() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("mcp: {e:#}");
                1
            }
        },
        _ => match parse_args(&args[1..]).and_then(|p| hqr::api::dispatch(cmd, &p)) {
            Ok(o) => {
                println!("{}", serde_json::to_string_pretty(&o.json).unwrap());
                0
            }
            Err(e) => {
                eprintln!("error: {e:#}");
                2
            }
        },
    };
    std::process::exit(code);
}
