"""Bench: render a config with the holly-qr exe, simulate captures, decode with 7 decoders.

Built-in (via `holly-qr simulate`): zxing-cpp, rxing, rqrr.  External (decoders.py): zbar,
opencv, opencv_aruco, wechat.  Every run is cached by config hash under research/work/runs/.
"""
import hashlib
import json
import os
import subprocess
import sys

import cv2

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
WORK = os.path.join(ROOT, "research", "work")
EXE = os.environ.get("HOLLY_QR", os.path.join(ROOT, "target", "release", "holly-qr"))
sys.path.insert(0, HERE)
import decoders  # noqa: E402

RUST = ["zxing-cpp", "rxing", "rqrr"]
EXT = ["zbar", "opencv", "opencv_aruco", "wechat"]
ALL = RUST + EXT
TEXT = "https://github.com/Yada912/holly-QR"


def exe(cmd, params):
    r = subprocess.run([EXE, cmd, "--json", json.dumps(params)], capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"{cmd} failed: {r.stderr.strip()}")
    return json.loads(r.stdout)


def img(name):
    return os.path.join(WORK, "img", name + ".png")


def bench(cfg, scenarios="standard", tag=None, png=None):
    """Render cfg (unless `png` is given), decode original + simulated captures with every decoder."""
    cfg = dict(cfg)
    cfg.setdefault("text", TEXT)
    key = hashlib.sha1(json.dumps([cfg, scenarios, png], sort_keys=True).encode()).hexdigest()[:16]
    d = os.path.join(WORK, "runs", key)
    cache = os.path.join(d, "result.json")
    if os.path.exists(cache):
        return json.load(open(cache))
    os.makedirs(d, exist_ok=True)
    res = {"tag": tag, "config": cfg}
    if png is None:
        png = os.path.join(d, "code.png")
        g = exe("generate", {**cfg, "out": png, "verify": False})
        res["symbol"], res["visual"] = g["symbol"], g["visual"]
        mpx = g["symbol"]["module_px"]
    else:
        mpx = cfg["module_px"]
    expected = cfg["text"]
    rows = {}
    # original (full resolution, colour) -> external decoders see real colour
    im = cv2.imread(png, cv2.IMREAD_UNCHANGED)
    if im.ndim == 3 and im.shape[2] == 4:  # composite on white
        a = im[:, :, 3:4] / 255.0
        im = (im[:, :, :3] * a + 255 * (1 - a)).astype("uint8")
    ext = decoders.decode_all(im, EXT)
    dec = exe("decode", {"path": png})[0]["results"]
    rows["original"] = {**{x["decoder"]: x["text"] == expected for x in dec}, **{k: v == expected for k, v in ext.items()}}
    sim = exe("simulate", {"path": png, "module_px_capture": mpx, "out": os.path.join(d, "sim"), "scenarios": scenarios})
    for s in sim:
        r = {x["decoder"]: x["text"] == expected for x in s["decoded"]}
        g = cv2.imread(s["file"], cv2.IMREAD_GRAYSCALE)
        r.update({k: v == expected for k, v in decoders.decode_all(cv2.cvtColor(g, cv2.COLOR_GRAY2BGR), EXT).items()})
        rows[s["scenario"]] = r
    res["rows"] = rows
    res["rate"] = {k: sum(r[k] for r in rows.values()) / len(rows) for k in ALL}
    res["png"] = png
    json.dump(res, open(cache, "w"))
    return res
