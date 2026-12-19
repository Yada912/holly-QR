# holly-QR

**How far can a QR code stop looking like a QR code and still scan?**

This repository has two parts:

* **The research** ([`research/PAPER.md`](research/PAPER.md)). It takes scanners apart stage by stage, turns everything they ignore into a design freedom, and measures each freedom against 7 decoders, up to WeChat's CNN-based reader. Headline: optimised codes differ from the source photo by a mean ΔE of only 3-7, and a high-end reader still decodes them.
* **The tool** (`holly-qr`, a single portable executable). It controls every one of those freedoms, scores the result with built-in decoders under simulated phone captures, searches for the least visible design that still scans, and runs as an **MCP server** for agents.

| | | |
|---|---|---|
| ![](research/figures/e9_rocket.png) | ![](research/figures/e9_chelsea.png) | ![](research/figures/e9_astronaut.png) |

*Output of `holly-qr optimize --preset ghost`. Every one of these is read by WeChat in all simulated close-up captures.*

## Quick start

```sh
# render + score (PNG, and an SVG next to it)
holly-qr generate --text https://example.com --image photo.jpg --preset ghost --out code.png --svg true

# push it to the limit: least visible design that still meets the scan goal
holly-qr optimize --text https://example.com --image photo.jpg --preset ghost --scenarios near --out best.png

# read / score any image (also images made with other tools, e.g. diffusion "QR art")
holly-qr decode   --path best.png
holly-qr evaluate --path art.png --text https://example.com --scenarios harsh

holly-qr capacity --text https://example.com   # versions, free bits per version and ECC
holly-qr presets                                # techniques: classic dots low-contrast halftone qart luminance ghost overlay
holly-qr schema                                 # every knob with its default
holly-qr animate  --text .. --image .. --out flicker.gif   # exploration: frame flicker
```

Every option is a field of the config (see `holly-qr schema`). Dotted flags set nested fields, for example `--data.core 0.33 --finder.shape circle --ecc H --quiet_zone 1`, and `--json '{...}'` merges a whole object. Output on stdout is always JSON.

### What can be changed

| area | knobs |
|---|---|
| payload | `text`, `mode`, `ecc`, `min_version`/`max_version`, `mask`, `qart` (steer free padding bits to the picture) |
| picture | `image`, `fit`, `contrast`, `brightness`, `luma` (which grey model to target) |
| data modules | `data.{core, shape, feather, margin, color}` (`color: keep` = change luminance only and keep the hue), `fill: per_pixel / flat` |
| finder / alignment | `{finder,alignment}.{geometry: rings / modules, shape, margin, color, draw_light}` |
| other patterns | `timing.*`, `format.*` (format and version info), each with `enabled` |
| quiet zone | `quiet_zone`, `quiet: image / solid / transparent`, `quiet_lighten` |
| robustness trade | `error_budget` (leave the most expensive codewords uncorrected), `threshold_window`, `threshold_passes` |
| output | `.png` or `.svg` from `--out`, `transparent` (RGBA overlay), `module_px`, `invert`, `mirror`, `dark`, `light` |
| optimiser goal | `--goal '{"min_rate": {"zxing-cpp": 0.85}, "cores": [...], "external": [...]}'`, `--scenarios standard / near / harsh / clean / [...]` |

Built-in decoders: **zxing-cpp**, **rxing** (ZXing), **rqrr** (quirc). Any other reader can join an optimiser goal as an external program that prints the decoded text. For example, WeChat's CNN reader:
`"external": [{"name": "wechat", "cmd": ["python3", "research/harness/decode_cli.py", "wechat"]}]`.

## MCP (for agents)

`holly-qr mcp` runs a stdio MCP server. Its tools are `generate`, `optimize`, `decode`, `evaluate`, `capacity`, `presets`, `schema` and `animate`, and they take the same arguments as the CLI. `generate` and `optimize` can return the PNG inline (`return_image: true`).

```json
{ "mcpServers": { "holly-qr": { "command": "C:\\Tools\\holly-qr.exe", "args": ["mcp"] } } }
```

Claude Code: `claude mcp add holly-qr -- C:\Tools\holly-qr.exe mcp`

## Build

```sh
cargo build --release                       # Linux/macOS, or Windows with MSVC
cargo test --release                        # encoder vs reference for all 40 versions × 4 ECC levels, QArt

# portable Windows .exe from Linux (static, no extra DLLs); CI does this on every push
sudo apt install mingw-w64
CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++-posix \
  cargo build --release --target x86_64-pc-windows-gnu
```

Building without the C++ zxing-cpp decoder: `cargo build --release --no-default-features`.

## Layout

```
src/qr.rs          encoder exposing module roles, codeword bits, free padding
src/qart.rs        GF(2) solver for the free bits (QArt)
src/render.rs      picture-aware renderer; src/svg.rs vector export
src/color.rs       luma models, hue-preserving luminance modulation, CIELAB
src/degrade.rs     camera simulation;  src/decode.rs built-in decoders;  src/evaluate.rs scoring
src/optimize.rs    goal-driven search;  src/metrics.rs visibility metrics
src/api.rs         JSON API shared by src/main.rs (CLI) and src/mcp.rs (MCP)
research/          PAPER.md, knowledge-graph.json, harness/ (bench + experiments), results/, figures/
```

## Licence

[PolyForm Noncommercial 1.0.0](LICENSE).
