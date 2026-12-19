# Notes for agents working on holly-QR

* Read `research/knowledge-graph.json` first. It maps scanner stages → techniques → config knobs → experiments → findings, with section numbers into `research/PAPER.md`. Open the paper or the code only for the node you need.
* Paper tables are generated, so never edit tables in `research/PAPER.md`. Edit `research/PAPER.src.md`, rerun `research/harness/experiments.py <exp>`, then `build_paper.py`.
* Bench runs are cached by config hash in `research/work/runs/` (gitignored). Delete it after changing the renderer.
* `cargo test --release` must pass. The encoder test compares against `qrcodegen` for every version and ECC level.
* The CLI and the MCP server share `src/api.rs`. Add a feature there once and both get it.
* The WeChat reader needs `research/harness/fetch_models.sh` and `opencv-contrib-python-headless==4.10.0.84`. OpenCV 5.x changed the WeChat API.
