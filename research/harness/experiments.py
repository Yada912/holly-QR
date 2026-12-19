"""All experiments of the paper. `python3 experiments.py e1 e2 ...` (or `all`).
Writes research/results/<exp>.json and <exp>.md (tables quoted in the paper)."""
import itertools
import re
import json
import os
import shutil
import sys
from multiprocessing import Pool

import cv2
import numpy as np

from bench import ALL, EXT, RUST, ROOT, TEXT, WORK, bench, exe, img

RES = os.path.join(ROOT, "research", "results")
FIG = os.path.join(ROOT, "research", "figures")
os.makedirs(RES, exist_ok=True)
os.makedirs(FIG, exist_ok=True)
IMAGES = ["astronaut", "coffee", "chelsea", "rocket", "camera", "immunohistochemistry"]
SHORT = {"zxing-cpp": "zxcpp", "rxing": "rxing", "rqrr": "quirc", "zbar": "zbar", "opencv": "ocv", "opencv_aruco": "ocv-ar", "wechat": "wechat"}

CLASSIC = {"preset": "classic"}
STRONG_PIC = {"preset": "luminance", "data": {"core": 0.6, "margin": 0.3}}


def pmap(f, items):
    with Pool(4) as p:
        return p.map(f, items)


def _b(args):
    label, cfg = args
    r = bench(cfg, tag=label)
    return label, r


def table(rows, extra_cols=()):
    head = "| variant | " + " | ".join(SHORT[d] for d in ALL) + "".join(f" | {c}" for c in extra_cols) + " |"
    sep = "|" + "---|" * (1 + len(ALL) + len(extra_cols))
    out = [head, sep]
    for label, r, extra in rows:
        cells = [f"{r['rate'][d]:.2f}" for d in ALL]
        out.append(f"| {label} | " + " | ".join(cells) + "".join(f" | {e}" for e in extra) + " |")
    return "\n".join(out)


def save(name, md, data):
    open(os.path.join(RES, name + ".md"), "w").write(md + "\n")
    json.dump(data, open(os.path.join(RES, name + ".json"), "w"), indent=1, default=str)
    print(md)


def run_grid(name, title, variants, extra=None):
    res = pmap(_b, variants)
    rows = []
    for label, r in res:
        e = extra(r) if extra else ()
        rows.append((label, r, e))
    md = f"### {title}\n\nPass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.\n\n" + table(rows, ([] if not extra else EXTRA_HEAD[name]))
    save(name, md, [{"label": l, "rate": r["rate"], "rows": r["rows"], "visual": r.get("visual"), "symbol": r.get("symbol")} for l, r in res])
    return res


EXTRA_HEAD = {}


def vis(r):
    v = r.get("visual") or {}
    f = lambda k: "-" if v.get(k) is None else f"{v[k]:.2f}"
    return (f("mean_delta_e"), f("ssim"))


# ---------------------------------------------------------------- E1 contrast floor
def e1():
    vs = []
    for d in [0.02, 0.04, 0.06, 0.08, 0.10, 0.14, 0.20, 0.30, 0.50, 1.0]:
        lo = round(255 * (0.5 - d / 2))
        hi = round(255 * (0.5 + d / 2))
        vs.append((f"ΔY={d:.2f} (#{lo:02x}… vs #{hi:02x}…)", {**CLASSIC, "dark": [lo] * 3, "light": [hi] * 3}))
    run_grid("e1_contrast", "E1 · Contrast floor (grey on grey, plain modules)", vs)


# ---------------------------------------------------------------- E2 sampling core size
def e2():
    vs = []
    for c in [0.12, 0.2, 0.25, 0.33, 0.4, 0.5, 0.7, 1.0]:
        vs.append((f"core {c:.2f} square", {"preset": "halftone", "image": img("astronaut"), "min_version": 8, "data": {"core": c}, "timing": {"core": c}, "format": {"core": c}}))
    for c in [0.25, 0.33, 0.5]:
        vs.append((f"core {c:.2f} circle", {"preset": "halftone", "image": img("astronaut"), "min_version": 8, "data": {"core": c, "shape": "circle"}, "timing": {"core": c, "shape": "circle"}, "format": {"core": c, "shape": "circle"}}))
    EXTRA_HEAD["e2_core"] = ["ΔE", "SSIM"]
    run_grid("e2_core", "E2 · How much of each module must carry the bit? (black/white ink cores over a photo)", vs, vis)


# ---------------------------------------------------------------- E3 finder disguise
def e3():
    base = {**STRONG_PIC, "image": img("astronaut"), "min_version": 8}
    vs = []
    for sh in ["square", "rounded", "circle", "diamond"]:
        vs.append((f"rings {sh}", {**base, "finder": {"shape": sh}, "alignment": {"shape": sh}}))
    for m in [0.1, 0.15, 0.2, 0.3, 0.45]:
        vs.append((f"circle rings margin {m}", {**base, "finder": {"shape": "circle", "margin": m}}))
    vs.append(("circle, no light rings", {**base, "finder": {"shape": "circle", "draw_light": False}}))
    vs.append(("finder as module cores 0.6", {**base, "finder": {"geometry": "modules", "module": {"core": 0.6}}}))
    vs.append(("finder as module cores 0.9", {**base, "finder": {"geometry": "modules", "module": {"core": 0.9}}}))
    EXTRA_HEAD["e3_finder"] = ["ΔE", "SSIM"]
    run_grid("e3_finder", "E3 · Finder-pattern disguises (photo, strong data modules)", vs, vis)


# ---------------------------------------------------------------- E4 which structures are needed
def e4():
    b = {**CLASSIC, "min_version": 7}
    vs = [
        ("all present (v7)", b),
        ("no timing patterns", {**b, "timing": {"enabled": False}}),
        ("no format/version info", {**b, "format": {"enabled": False}}),
        ("no alignment patterns", {**b, "alignment": {"geometry": "modules", "module": {"enabled": False}}}),
        ("no finder separators", {**b, "finder": {"draw_light": False}}),
        ("no timing + no alignment", {**b, "timing": {"enabled": False}, "alignment": {"geometry": "modules", "module": {"enabled": False}}}),
    ]
    # on a photo, "not drawn" means the picture shows instead of white
    p = {**STRONG_PIC, "image": img("coffee"), "min_version": 7}
    vs += [
        ("photo: all present", p),
        ("photo: no timing", {**p, "timing": {"enabled": False}}),
        ("photo: no format/version", {**p, "format": {"enabled": False}}),
        ("photo: no alignment", {**p, "alignment": {"geometry": "modules", "module": {"enabled": False}}}),
    ]
    run_grid("e4_roles", "E4 · Which function patterns do decoders actually need?", vs)


# ---------------------------------------------------------------- E5 quiet zone
def e5():
    vs = []
    for q in [0, 1, 2, 4]:
        vs.append((f"photo, quiet {q}, picture continues", {**STRONG_PIC, "image": img("chelsea"), "min_version": 6, "quiet_zone": q}))
        vs.append((f"photo, quiet {q}, solid white", {**STRONG_PIC, "image": img("chelsea"), "min_version": 6, "quiet_zone": q, "quiet": "solid"}))
    run_grid("e5_quiet", "E5 · Quiet zone width and content", vs)


# ---------------------------------------------------------------- E6 QArt agreement (no decoding)
def e6():
    rows = []
    for im, v, e, q in itertools.product(["astronaut", "camera", "coffee"], [5, 10, 15, 20, 25], ["L", "M", "H"], [True, False]):
        g = exe("generate", {"image": img(im), "min_version": v, "max_version": v, "ecc": e, "qart": q, "verify": False, "preset": "qart", "data": {"core": 1.0, "color": "keep", "margin": 0.0}})
        st = g["symbol"]["qart"]
        rows.append({"image": im, "version": v, "ecc": e, "qart": q, "agree": None if not st else st["agree_fraction"], "free_bits": None if not st else st["free_bits"]})
    # baseline agreement without qart: measure via a qart=false run is not reported by symbol; compute below
    md = ["### E6 · QArt: share of data modules that already match the picture", "", "| image | version | ECC | free bits | agree (QArt) |", "|---|---|---|---|---|"]
    for r in rows:
        if r["qart"]:
            md.append(f"| {r['image']} | {r['version']} | {r['ecc']} | {r['free_bits']} | {r['agree']:.3f} |")
    save("e6_qart", "\n".join(md), rows)


# ---------------------------------------------------------------- E7 error budget
def e7():
    vs = []
    for im in ["astronaut", "rocket"]:
        for eb in [0.0, 0.25, 0.5, 0.75, 1.0]:
            vs.append((f"{im} ECC H budget {eb}", {"preset": "luminance", "ecc": "H", "image": img(im), "min_version": 8, "error_budget": eb, "data": {"core": 0.5, "margin": 0.3}}))
    EXTRA_HEAD["e7_budget"] = ["ΔE", "SSIM"]
    run_grid("e7_budget", "E7 · Spending the error-correction budget on picture fidelity", vs, vis)


# ---------------------------------------------------------------- E8 colour / luma models
def iso_colour(model, grey=128):
    """Colour with the same BT.709 (human) luminance as `grey` but the lowest `model` grey."""
    W = {"bt601": (0.299, 0.587, 0.114), "zxing": (0.25, 0.5, 0.25), "green": (0, 1, 0)}[model]
    best = None
    y0 = grey / 255
    for r in range(0, 256, 3):
        for b in range(0, 256, 3):
            # solve g for equal 709 luma
            g = (y0 - 0.2126 * r / 255 - 0.0722 * b / 255) / 0.7152 * 255
            if not 0 <= g <= 255:
                continue
            c = np.array([r, g, b]) / 255
            ym = float(np.dot(W, c))
            gap = y0 - ym
            if best is None or gap > best[0]:
                best = (gap, (r, int(round(g)), b))
    return best


def e8():
    vs = []
    for model in ["bt601", "zxing"]:
        gap, col = iso_colour(model)
        vs.append((f"isoluminant (BT.709) colour #{col[0]:02x}{col[1]:02x}{col[2]:02x} on grey; {model} sees ΔY={gap:.3f}", {**CLASSIC, "dark": list(col), "light": [128] * 3}))
    for d in [0.1, 0.2]:
        # same luminance gap, in pure chroma direction vs pure grey
        lo = round(255 * (0.5 - d / 2)); hi = round(255 * (0.5 + d / 2))
        vs.append((f"grey ΔY={d}", {**CLASSIC, "dark": [lo] * 3, "light": [hi] * 3}))
        vs.append((f"blue dark / yellow light, ΔY601={d}", {**CLASSIC, "dark": [lo - 20, lo - 20, min(255, lo + 140)], "light": [min(255, hi + 20), min(255, hi + 20), max(0, hi - 140)]}))
    vs.append(("red on black (classic 'invisible' red)", {**CLASSIC, "dark": [0, 0, 0], "light": [200, 0, 0]}))
    vs.append(("blue on black", {**CLASSIC, "dark": [0, 0, 0], "light": [0, 0, 255]}))
    run_grid("e8_colour", "E8 · Colour: scanners see one grey channel", vs)


# ---------------------------------------------------------------- E9 optimiser frontier
HERE = os.path.dirname(os.path.abspath(__file__))
WECHAT = {"name": "wechat", "cmd": [sys.executable, os.path.join(HERE, "decode_cli.py"), "wechat"]}
# "high-end" goal: WeChat's CNN reader must read every close-up capture, zxing-cpp most of them
GOAL_HIGH = {"min_rate": {"wechat": 1.0, "zxing-cpp": 0.8}, "external": [WECHAT]}


def _opt(im):
    out = os.path.join(WORK, "opt", f"{im}.png")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    o = exe("optimize", {"preset": "ghost", "image": img(im), "min_version": 8, "out": out, "goal": GOAL_HIGH, "scenarios": "near"})
    cfg = o["config"]
    r = bench({k: v for k, v in cfg.items()}, tag=im, scenarios="near")
    return im, o, r


def e9():
    res = pmap(_opt, IMAGES)
    rows = []
    for im, o, r in res:
        v = o["visual"]
        rows.append((im, r, (f"{v['mean_delta_e']:.2f}", f"{v['ssim']:.3f}", f"{v['changed_area']:.2f}", f"{o['config']['data']['core']:.2f}", f"{o['config']['data']['margin']:.3f}", f"{o['config']['finder']['margin']:.3f}")))
        shutil.copy(r["png"], os.path.join(FIG, f"e9_{im}.png"))
        shutil.copy(img(im), os.path.join(WORK, f"orig_{im}.png"))
    md = "### E9 · Optimiser frontier: least visible 'ghost' code that WeChat reads in every close-up capture and zxing-cpp in ≥ 80 %\n\nCaptures: original + the 5 close-up ('near') scenarios.\n\n" + table(rows, ["ΔE", "SSIM", "changed", "core", "data margin", "finder margin"])
    save("e9_frontier", md, [{"image": im, "opt": o, "rate": r["rate"], "rows": r["rows"]} for im, o, r in res])


def _opt_goal(args):
    im, goal, label = args
    out = os.path.join(WORK, "opt", f"{im}_{label}.png")
    o = exe("optimize", {"preset": "ghost", "image": img(im), "min_version": 8, "out": out, "goal": goal, "scenarios": "standard"})
    r = bench(o["config"], tag=label)
    return im, label, o, r


def e9b():
    """Stricter goals: all three built-in decoders, and harsh captures."""
    jobs = []
    for im in ["astronaut", "coffee", "rocket"]:
        jobs.append((im, {"min_rate": {"zxing-cpp": 0.85}}, "standard: zx>=0.85"))
        jobs.append((im, {"min_rate": {"zxing-cpp": 1.0, "rxing": 1.0}}, "standard: zx+rx all"))
        jobs.append((im, {"min_rate": {"wechat": 1.0}, "external": [WECHAT]}, "standard: wechat all"))
    res = pmap(_opt_goal, jobs)
    rows = [(f"{im}: {label}", r, (f"{o['visual']['mean_delta_e']:.2f}", f"{o['visual']['ssim']:.3f}", str(o['met_goal']))) for im, label, o, r in res]
    md = "### E9b · Optimiser under different goals (standard scenarios incl. 3-4 px/module far captures)\n\n" + table(rows, ["ΔE", "SSIM", "met"])
    for im, label, o, r in res:
        shutil.copy(r["png"], os.path.join(FIG, f"e9b_{im}_{re.sub(r'[^A-Za-z0-9]+', '_', label).strip('_')}.png"))
    save("e9b_goals", md, [{"image": im, "goal": label, "visual": o["visual"], "rate": r["rate"]} for im, label, o, r in res])


# ---------------------------------------------------------------- E10 transparent overlay
def _ver(args):
    v, im = args
    mpx = max(4, round(760 / (17 + 4 * v + 8)))
    out = os.path.join(WORK, "opt", f"ver_{im}_{v}.png")
    o = exe("optimize", {"preset": "ghost", "image": img(im), "min_version": v, "max_version": v, "module_px": mpx, "out": out, "goal": GOAL_HIGH, "scenarios": "near"})
    r = bench(o["config"], tag=f"v{v}", scenarios="near")
    return v, im, mpx, o, r


def e13():
    """Version (module count) at a fixed ~760 px canvas: more, smaller modules."""
    res = pmap(_ver, [(v, "coffee") for v in [5, 7, 10, 14, 18, 24]])
    rows = [(f"{im} v{v} ({17+4*v} modules, {mpx}px)", r, (f"{o['visual']['mean_delta_e']:.2f}", f"{o['visual']['ssim']:.3f}", str(o['met_goal']), f"{o['config']['data']['core']:.2f}")) for v, im, mpx, o, r in res]
    for v, im, mpx, o, r in res:
        shutil.copy(r["png"], os.path.join(FIG, f"e13_{im}_v{v}.png"))
    md = "### E13 · More modules vs fewer (fixed canvas, high-end goal, close-up captures)\n\n" + table(rows, ["ΔE", "SSIM", "met", "core"])
    save("e13_version", md, [{"version": v, "visual": o["visual"], "rate": r["rate"], "met": o["met_goal"]} for v, im, mpx, o, r in res])


def e10():
    ov = exe("generate", {"preset": "overlay", "text": TEXT, "out": os.path.join(WORK, "overlay.png"), "verify": False})
    mpx = ov["symbol"]["module_px"]
    o = cv2.imread(os.path.join(WORK, "overlay.png"), cv2.IMREAD_UNCHANGED)
    rows = []
    for bg in ["white", "astronaut", "coffee", "camera", "hubble_deep_field"]:
        h, w = o.shape[:2]
        if bg == "white":
            b = np.full((h, w, 3), 255, np.uint8)
        else:
            b = cv2.resize(cv2.imread(img(bg)), (w, h))
        a = o[:, :, 3:4] / 255.0
        comp = (o[:, :, :3] * a + b * (1 - a)).astype(np.uint8)
        p = os.path.join(WORK, f"overlay_on_{bg}.png")
        cv2.imwrite(p, comp)
        r = bench({"text": TEXT, "module_px": mpx, "bg": bg}, png=p, tag=bg)
        rows.append((f"overlay on {bg}", r, ()))
    md = "### E10 · Transparent overlay (black dots, 0.33 core, no background) composited over different pictures\n\n" + table(rows)
    save("e10_overlay", md, [{"label": l, "rate": r["rate"]} for l, r, _ in rows])


# ---------------------------------------------------------------- E11 inverted / mirrored
def e11():
    vs = [("normal", CLASSIC), ("inverted (light on dark)", {**CLASSIC, "invert": True}), ("mirrored", {**CLASSIC, "mirror": True}), ("inverted + mirrored", {**CLASSIC, "invert": True, "mirror": True})]
    run_grid("e11_invert", "E11 · Inverted and mirrored symbols", vs)


# ---------------------------------------------------------------- E12 flicker
def e12():
    rows = []
    for m in [0.08, 0.15, 0.3]:
        out = os.path.join(WORK, f"flicker_{m}.gif")
        a = exe("animate", {"preset": "luminance", "image": img("astronaut"), "min_version": 8, "out": out, "data": {"core": 0.6, "margin": m}})
        ok = lambda k: sum(x["text"] == TEXT for x in a[k])
        rows.append((m, ok("frame_a"), ok("frame_b_complement"), ok("average_seen_by_eye"), a["average_mean_delta_e"]))
    md = ["### E12 · Complementary-frame flicker (frame A = code, frame B = luminance complement)", "", "| margin | built-in decoders reading A (of 3) | reading B | reading the average | ΔE of average vs picture |", "|---|---|---|---|---|"]
    md += [f"| {m} | {a} | {b} | {c} | {d:.2f} |" for m, a, b, c, d in rows]
    save("e12_flicker", "\n".join(md), rows)


EXPS = {k: v for k, v in globals().items() if k.startswith("e") and k[1:].rstrip("b").isdigit()}

if __name__ == "__main__":
    names = sys.argv[1:] or ["all"]
    if names == ["all"]:
        names = list(EXPS)
    for n in names:
        print(f"== {n}", flush=True)
        EXPS[n]()
