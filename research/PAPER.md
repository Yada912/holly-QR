# How far can a QR code stop looking like a QR code and still scan?

*holly-QR research paper, December 2026. Toolkit: `holly-qr` (Rust, this repository). All numbers in this paper are produced by `research/harness/experiments.py` and can be regenerated; tables are inlined from `research/results/` by `research/harness/build_paper.py`.*

## Abstract

A QR code is usually recognisable at a glance: a black-and-white grid with three big squares in the corners. Scanners need much less than that. We take a QR decoder apart stage by stage, list what each stage actually relies on, and turn every stage that ignores something into a design freedom. We then build a Rust toolkit that controls all of these freedoms at once (a QR encoder that exposes its free bits and module roles, a picture-aware renderer, a camera simulator, three built-in decoders, an optimiser and an MCP server), and measure the freedoms against seven decoders. These range from the 1:1:3:1:1 run-length readers (ZBar, quirc, OpenCV) to WeChat's CNN-based reader, the most capable open model of a modern phone scanner. Main results: (1) WeChat reads codes with **2-4 % luminance contrast** in clean captures, while ratio-based readers need 8-14 %. (2) Only the **format information, a finder signal and a small patch at each module centre** must carry the code. Timing patterns, separators, alignment patterns, the remainder bits and most of every module are free for at least the strongest readers. (3) Steering the free padding bits (QArt) makes **55-89 %** of the data modules agree with the picture at no cost. (4) Combining everything, the optimiser finds codes that differ from the source photo by a **mean CIELAB ΔE of 3.3-7.2** (a ΔE of about 2-3 is the "just noticeable" range) and that WeChat still reads in every simulated close-up capture. The price is capture distance: designs that must also scan from far away (3 px per module) are about twice as visible.

## 1. Question and definitions

*Looks like a QR code* is measured on the rendered image against the picture it is meant to look like:

| metric | meaning |
|---|---|
| mean ΔE | mean CIELAB ΔE76 between output and picture over the code area (0 = identical, ≈2.3 = just noticeable) |
| changed area | share of code-area pixels changed by more than ΔE 3 |
| SSIM | structural similarity of luminance (1 = identical) |
| binarity | share of pixels that are almost pure black or white, which is the classic QR look |
| module contrast | RMS luminance spread of module centres, which is how strongly the grid reads |

*Still scans* is measured as the share of captures that a decoder reads with the **exact** payload. A capture is either the full-resolution original or one of the simulated phone captures (`holly-qr schema` lists them):

| set | captures |
|---|---|
| standard | clean 6 px/module · far 3 px/module + blur · blur σ 1.2 · noise σ 0.05 + JPEG q60 · 15 % perspective + 8° rotation · 50 % light ramp + under-exposure · far combo (4 px, rotation, blur, noise, JPEG) |
| near | the close-up subset (≥ 5 px/module): clean, blur, noise+JPEG, tilt, light |
| harsh | standard + 2.5 px/module, dim and noisy, 30 % perspective with 20° rotation |

Decoders: **zxing-cpp** 3.x (built into the exe), **rxing** (Rust port of Java ZXing, built in), **quirc** (via rqrr, built in), **ZBar** 0.23, **OpenCV 4.10** `QRCodeDetector` and `QRCodeDetectorAruco`, and **WeChat** (`cv2.wechat_qrcode`, a CNN detector plus CNN super-resolution plus a ZXing-derived decoder). The proprietary readers in iOS (Vision) and Android (ML Kit / Google Lens) cannot run headless. WeChat is the closest open stand-in: like them it finds codes with a learned detector rather than a run-length rule. Section 7 explains how to check results on real phones.

## 2. How a scanner reads a QR code, and what each stage ignores

The table is the core of the method. Every "ignored" cell is a freedom used in Section 3.

| # | stage | what it relies on | what it ignores |
|---|---|---|---|
| 2.1 | grey conversion | one weighted sum of gamma-encoded R'G'B': BT.601 (OpenCV, ZBar, zxing-cpp) or (R+2G+B)/4 (Java ZXing) | hue and saturation |
| 2.2 | binarisation | a **local** threshold: the mean of a window a few modules wide (ZXing HybridBinarizer: 8×8 px blocks over a 5×5 block neighbourhood; quirc: running row average) | absolute brightness and slow gradients |
| 2.3 | finder detection | ratio readers: dark-light-dark-light-dark runs in 1:1:3:1:1 along scan lines, cross-checked vertically. WeChat: an SSD-style CNN trained on real codes | shape off the scan lines (circles also give 1:1:3:1:1 through the centre), and for the CNN even the exact ratio |
| 2.4 | grid fit | perspective from the three finders plus the bottom-right alignment pattern. quirc also measures the **timing patterns** to estimate size | for most readers, the timing patterns and the other alignment patterns |
| 2.5 | sampling | one pixel or a small patch at each **module centre** | roughly 60-90 % of each module's area |
| 2.6 | format/version | 15-bit BCH word, two copies (plus 18-bit version words from v7) | nothing. This is mandatory |
| 2.7 | Reed-Solomon | per block, up to ⌊ecc/2⌋ wrong codewords | any errors within that budget |
| 2.8 | bitstream parse | segments until the terminator `0000` | everything after the terminator (the padding codewords) |

## 3. Design freedoms

### 3.1 Payload level: free bits, version, ECC, mask

* **Free padding bits (QArt).** After the terminator, the remaining data codewords are padding that no decoder reads (stage 2.8). Every ECC bit is a GF(2)-linear function of the data bits, so every module of a block is an affine function of that block's free bits. Following Cox's QArt [2], `holly-qr` solves for the free bits by incremental Gauss-Jordan elimination. It takes modules in order of how strongly the picture wants them dark or light, so that as many important modules as possible get the colour the picture wants. This costs nothing in robustness: the symbol is a perfectly valid, error-free code. The number of modules that can be pinned equals the number of free bits, which grows with version and shrinks with ECC level (E6).
* **Version.** A higher version gives more, smaller modules. Each module covers less of the picture, so it is less visible per module, but it needs more camera resolution (E13).
* **ECC level.** L gives the most free bits (best agreement, E6). H gives the most error budget (3.2).
* **Mask.** Among the 8 masks, the one whose fixed modules (format bits, plus the outcome of the solver) best match the picture is chosen.
* **Mode.** Byte mode is used for URLs. A shorter payload leaves more padding, so URL shorteners directly buy picture fidelity.

### 3.2 Error-correction budget

Each block can lose ⌊ecc/2⌋ codewords. Logo-in-the-middle codes spend this budget on one area. `error_budget` spends a chosen share of it on the **most expensive** codewords, those whose modules would need the largest visible correction, and leaves them uncorrected. Every codeword spent is robustness taken away from the camera (E7).

### 3.3 Module level: where, how much and in what colour

* **Centre cores (halftone).** Because sampling hits the module centre (stage 2.5), only a core of side `core` (as a fraction of the module) needs the code's colour. The rest of the module is picture. This is the idea behind Chu et al.'s halftone QR codes [3], which use a 3×3 sub-module grid with only the centre fixed.
* **Luminance-only modulation.** Scanners see one grey value (stage 2.1), so the core does not need black or white ink. It only needs its grey on the correct side of the local threshold, with a margin. `holly-qr` scales the picture's own colour toward black (for dark modules) or toward white (for light modules) just far enough. This keeps hue exactly, changes scanner grey linearly, and is the smallest such change. It is close in spirit to Garateguy et al.'s optimised luminance embedding [4]. Pixels that already satisfy the target are not touched, so in dark areas dark modules are free and in bright areas light modules are free.
* **Local threshold model.** Targets are set relative to an estimate of the reader's local threshold (`threshold_window`, default 5 modules). A second render pass re-estimates that threshold on the finished image, because the corrections themselves shift the local mean.
* **Contrast.** `margin` sets how far past the threshold a core is pushed. E1 measures the floor with plain grey-on-grey codes.
* **Colour.** Because only one grey channel survives, colours with equal grey are identical to a scanner and colours with equal *human* luminance (BT.709) can differ slightly in scanner grey (BT.601 or ZXing weights). E8 tests whether that can be exploited.
* **Shapes.** Cores can be squares, circles, diamonds or rounded squares. Rounder cores read less as a grid.
* **Transparency.** `transparent` writes an RGBA overlay that contains only the cores, to print or composite over arbitrary content (E10).

### 3.4 Function patterns

* **Finders** can be drawn as concentric rings in any centrally symmetric shape: square, rounded, circle or diamond. Any line through the centre still crosses dark-light-dark-light-dark in 1:1:3:1:1. They can also be lowered in contrast with hue-preserving modulation like the data, have their light rings omitted (`draw_light: false`), or be drawn as module cores only (`geometry: modules`), which removes the continuous runs entirely (E3).
* **Timing patterns, alignment patterns, separators and remainder bits** can each be left undrawn so the picture shows through (E4). Remainder bits carry nothing and are never drawn.
* **Format and version information** must be drawn (E4).
* **Quiet zone.** Its width and whether it shows the picture or solid white are configurable (E5).

### 3.5 Geometry

Inverted (light-on-dark) and mirrored symbols are part of the standard's reflectance and orientation variants. Support for them varies by decoder (E11).

### 3.6 Time

A display can alternate frame A (picture plus code) with frame B (picture minus code, the luminance complement). The eye integrates their average, which is the picture, while a short camera exposure catches one frame. This is temporal psychovisual modulation as used by InFrame [9] and HiLight [10]. `holly-qr animate` writes such a pair (E12).

### 3.7 Generative approaches (related work)

A different line of work generates the picture *around* the code instead of embedding the code *into* a given picture. Examples are stylised codes such as ArtCoder [6] and Xu et al. [5], and diffusion models with ControlNet conditioning ("QR Code Monster" [8], Text2QR [11], DiffQRCoder [7]). These can look less like QR codes because the picture itself is invented to contain the pattern. They do not preserve a given image, and their scannability is usually checked only on a few readers. `holly-qr evaluate` can score any such image under the same captures and decoders, and `holly-qr optimize` addresses the complementary problem: keep *this* picture.

## 4. The toolkit

`holly-qr` is one portable executable (Windows `.exe`, Linux and macOS builds from the same source). It has a CLI and a built-in MCP server (`holly-qr mcp`). Both expose the same JSON API, so humans and agents get the same features.

1. **Encoder** (`src/qr.rs`). A clean-room ISO/IEC 18004 encoder that exposes the role of every module, the block, codeword and bit each data module carries, and the message/padding split. It is verified bit for bit against Nayuki's `qrcodegen` for all 40 versions × 4 ECC levels (`cargo test`).
2. **QArt solver** (`src/qart.rs`). Per-block incremental GF(2) Gauss-Jordan elimination over the free bits (3.1).
3. **Renderer** (`src/render.rs`, `src/svg.rs`). Configures each role separately (data, timing, format, finder, alignment, quiet zone) and outputs PNG, plus SVG with the picture embedded and every correction as a vector shape.
4. **Optimiser** (`src/optimize.rs`). For each candidate core size it bisects a global data-contrast scale, then bisects the finder/alignment contrast, then keeps the candidate with the lowest mean ΔE that meets the goal. A goal is a minimum pass rate per decoder over a capture set. Decoders that cannot be linked in (WeChat) join the goal through an **external decoder hook**: any program that prints the decoded text, here `research/harness/decode_cli.py`.
5. **Camera simulator and decoders** (`src/degrade.rs`, `src/decode.rs`, `src/evaluate.rs`). Resampling to N px per module, Gaussian blur, sensor noise, JPEG, true homography plus rotation, illumination ramp and exposure.
6. **Bench** (`research/harness`). Adds ZBar, the two OpenCV readers and WeChat, runs all experiments and caches every run by configuration hash.

**Pictures.** Seven images from the scikit-image 0.26 data module [12], chosen for different content and all free of copyright restrictions: *astronaut* (NASA, Eileen Collins, public domain), *coffee* (Rachel Michetti, CC0), *chelsea* (Stefan van der Walt, CC0), *rocket* (SpaceX DSCOVR launch, public domain), *camera* (Lav Varshney, CC0), *immunohistochemistry* (CMMI, no known restrictions) and *hubble_deep_field* (NASA, public domain). User-supplied images work the same way (`--image path`).

Payload for all experiments: `https://github.com/Yada912/holly-QR` (35 bytes).

## 5. Experiments

### E1 · Contrast floor

Pass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat |
|---|---|---|---|---|---|---|---|
| ΔY=0.02 (#7d… vs #82…) | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.25 |
| ΔY=0.04 (#7a… vs #85…) | 0.00 | 0.00 | 0.00 | 0.38 | 0.50 | 0.00 | 0.75 |
| ΔY=0.06 (#78… vs #87…) | 0.00 | 0.00 | 0.00 | 0.62 | 0.50 | 0.50 | 0.75 |
| ΔY=0.08 (#75… vs #8a…) | 0.50 | 0.00 | 0.00 | 0.62 | 0.62 | 0.38 | 0.75 |
| ΔY=0.10 (#73… vs #8c…) | 0.50 | 0.00 | 0.25 | 0.62 | 0.62 | 0.50 | 0.75 |
| ΔY=0.14 (#6e… vs #91…) | 0.50 | 0.00 | 0.50 | 0.62 | 0.75 | 0.75 | 1.00 |
| ΔY=0.20 (#66… vs #99…) | 0.62 | 0.25 | 0.62 | 0.62 | 0.88 | 0.75 | 1.00 |
| ΔY=0.30 (#59… vs #a6…) | 0.88 | 0.62 | 0.62 | 0.75 | 0.88 | 1.00 | 1.00 |
| ΔY=0.50 (#40… vs #bf…) | 1.00 | 1.00 | 0.50 | 1.00 | 1.00 | 1.00 | 1.00 |
| ΔY=1.00 (#00… vs #ff…) | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 |

The full-resolution original is the most forgiving capture. There, WeChat reads ΔY = 0.02 (about 5 grey levels), ZBar and OpenCV read 0.04-0.06, zxing-cpp reads 0.08, and rxing needs 0.5. In the simulated captures, the *light* scenario (50 % illumination ramp and 0.8× exposure) and the noisy far *combo* break every reader below about ΔY 0.14. **Low contrast survives resolution loss and blur. It does not survive uneven light combined with noise.** WeChat's super-resolution model lets it read the 2 % code after 6 px/module resampling, which no classic reader does.

### E2 · How much of each module must carry the bit?

Pass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat | ΔE | SSIM |
|---|---|---|---|---|---|---|---|---|---|
| core 0.12 square | 0.25 | 0.12 | 0.00 | 0.00 | 0.00 | 0.00 | 0.25 | 9.50 | 0.68 |
| core 0.20 square | 0.25 | 0.25 | 0.00 | 0.00 | 0.00 | 0.00 | 0.25 | 9.51 | 0.67 |
| core 0.25 square | 0.62 | 0.62 | 0.00 | 0.38 | 0.00 | 0.00 | 0.62 | 12.63 | 0.52 |
| core 0.33 square | 0.62 | 0.62 | 0.00 | 0.25 | 0.00 | 0.00 | 0.75 | 12.76 | 0.51 |
| core 0.40 square | 0.62 | 0.62 | 0.00 | 0.38 | 0.00 | 0.00 | 0.75 | 12.89 | 0.51 |
| core 0.50 square | 1.00 | 1.00 | 0.25 | 0.88 | 0.00 | 0.00 | 1.00 | 18.13 | 0.33 |
| core 0.70 square | 1.00 | 1.00 | 0.38 | 1.00 | 0.00 | 0.00 | 1.00 | 25.67 | 0.24 |
| core 1.00 square | 1.00 | 1.00 | 0.50 | 1.00 | 0.38 | 1.00 | 1.00 | 47.67 | 0.23 |
| core 0.25 circle | 0.25 | 0.25 | 0.00 | 0.00 | 0.00 | 0.00 | 0.25 | 9.57 | 0.67 |
| core 0.33 circle | 0.50 | 0.50 | 0.00 | 0.12 | 0.00 | 0.00 | 0.62 | 11.70 | 0.55 |
| core 0.50 circle | 1.00 | 1.00 | 0.25 | 0.88 | 0.00 | 0.00 | 1.00 | 16.98 | 0.36 |

With black and white cores over a photo, a core of 0.25 (one sixteenth of the module area) is read by zxing-cpp, rxing and WeChat in every close-up capture. Under far capture (3 px/module) and strong blur, small cores dissolve, and a core of at least 0.5 is needed. ZBar needs at least 0.4. OpenCV's readers need full modules: they validate module uniformity. Squares and circles of the same side behave alike (the circle reads slightly worse at small sizes because it has less area). **Core size is a direct trade-off against capture resolution**: required core × px-per-module ≈ 2 px or more.

### E3 · Finder disguises

Pass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat | ΔE | SSIM |
|---|---|---|---|---|---|---|---|---|---|
| rings square | 0.88 | 0.88 | 0.00 | 0.75 | 0.00 | 0.00 | 1.00 | 13.18 | 0.40 |
| rings rounded | 0.75 | 0.75 | 0.00 | 0.75 | 0.00 | 0.00 | 1.00 | 12.99 | 0.40 |
| rings circle | 0.62 | 0.75 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 12.47 | 0.41 |
| rings diamond | 0.25 | 0.50 | 0.00 | 0.00 | 0.00 | 0.00 | 1.00 | 10.99 | 0.43 |
| circle rings margin 0.1 | 0.25 | 0.12 | 0.00 | 0.38 | 0.00 | 0.00 | 0.88 | 11.25 | 0.41 |
| circle rings margin 0.15 | 0.38 | 0.25 | 0.00 | 0.50 | 0.00 | 0.00 | 0.88 | 11.62 | 0.41 |
| circle rings margin 0.2 | 0.62 | 0.50 | 0.00 | 0.50 | 0.00 | 0.00 | 0.88 | 12.01 | 0.41 |
| circle rings margin 0.3 | 0.62 | 0.75 | 0.00 | 0.75 | 0.00 | 0.00 | 0.88 | 12.84 | 0.40 |
| circle rings margin 0.45 | 0.75 | 0.75 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 14.04 | 0.40 |
| circle, no light rings | 0.00 | 0.00 | 0.00 | 0.12 | 0.00 | 0.00 | 0.75 | 11.95 | 0.42 |
| finder as module cores 0.6 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 11.28 | 0.40 |
| finder as module cores 0.9 | 0.00 | 0.00 | 0.00 | 0.12 | 0.00 | 0.00 | 1.00 | 12.62 | 0.39 |

Square, rounded and circular rings all work for the ratio readers. Diamonds hurt them, because scan lines no longer cross equal widths. Lowering the finder contrast costs zxing-cpp and rxing first. **WeChat is indifferent to all of it.** It reads finders with no light rings, and even finders drawn as separate module dots (core 0.9), which removes the 1:1:3:1:1 runs entirely and stops every ratio reader. A learned detector recognises the *appearance* of a finder, not the run-length rule. This is the clearest sign that "high-end" readers allow much more disguise than the standard implies. At core 0.6 even WeChat loses it: the dots no longer look enough like an eye.

### E4 · Which function patterns are really needed?

Pass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat |
|---|---|---|---|---|---|---|---|
| all present (v7) | 1.00 | 1.00 | 0.88 | 1.00 | 1.00 | 1.00 | 1.00 |
| no timing patterns | 1.00 | 1.00 | 0.00 | 1.00 | 1.00 | 1.00 | 1.00 |
| no format/version info | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| no alignment patterns | 1.00 | 1.00 | 0.00 | 0.88 | 0.62 | 0.62 | 1.00 |
| no finder separators | 1.00 | 1.00 | 0.88 | 1.00 | 1.00 | 1.00 | 1.00 |
| no timing + no alignment | 1.00 | 1.00 | 0.00 | 0.88 | 0.50 | 0.00 | 1.00 |
| photo: all present | 1.00 | 1.00 | 0.38 | 1.00 | 0.00 | 0.00 | 1.00 |
| photo: no timing | 1.00 | 1.00 | 0.00 | 1.00 | 0.00 | 0.00 | 1.00 |
| photo: no format/version | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| photo: no alignment | 0.88 | 0.88 | 0.00 | 0.00 | 0.00 | 0.00 | 1.00 |

**Format information is the only structure every reader needs** (removing it fails 100 %). Timing patterns matter only to quirc. Alignment patterns matter to OpenCV, a little to ZBar, and not at all to zxing-cpp, rxing or WeChat. Separators matter to nobody. So in a v7 code, 2 × 25 timing modules, every alignment pattern and the separators can be handed back to the picture.

### E5 · Quiet zone

Pass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat |
|---|---|---|---|---|---|---|---|
| photo, quiet 0, picture continues | 0.88 | 1.00 | 0.25 | 0.88 | 0.00 | 0.00 | 1.00 |
| photo, quiet 0, solid white | 0.88 | 1.00 | 0.25 | 0.88 | 0.00 | 0.00 | 1.00 |
| photo, quiet 1, picture continues | 1.00 | 1.00 | 0.25 | 0.88 | 0.00 | 0.00 | 1.00 |
| photo, quiet 1, solid white | 1.00 | 1.00 | 0.25 | 1.00 | 0.00 | 0.00 | 1.00 |
| photo, quiet 2, picture continues | 1.00 | 1.00 | 0.12 | 1.00 | 0.00 | 0.00 | 1.00 |
| photo, quiet 2, solid white | 1.00 | 1.00 | 0.25 | 0.75 | 0.00 | 0.00 | 1.00 |
| photo, quiet 4, picture continues | 1.00 | 1.00 | 0.12 | 1.00 | 0.00 | 0.00 | 1.00 |
| photo, quiet 4, solid white | 1.00 | 1.00 | 0.25 | 0.88 | 0.00 | 0.00 | 1.00 |

The picture can run straight into the code. zxing-cpp, rxing, ZBar and WeChat read with a 1-module quiet zone made of picture, and WeChat and rxing read with none. The standard's 4-module white border is not needed by modern readers.

### E6 · QArt agreement

Share of data modules whose value already matches the picture (thresholded at the local mean) after steering the free bits. The table lists the astronaut image. The JSON file has *camera* and *coffee* too.

| image | version | ECC | free bits | agree (QArt) |
|---|---|---|---|---|
| astronaut | 5 | L | 568 | 0.780 |
| astronaut | 5 | M | 392 | 0.706 |
| astronaut | 5 | H | 72 | 0.555 |
| astronaut | 10 | L | 1888 | 0.849 |
| astronaut | 10 | M | 1424 | 0.768 |
| astronaut | 10 | H | 672 | 0.634 |
| astronaut | 15 | L | 3880 | 0.872 |
| astronaut | 15 | M | 3016 | 0.788 |
| astronaut | 15 | H | 1480 | 0.652 |
| astronaut | 20 | L | 6584 | 0.878 |
| astronaut | 20 | M | 5048 | 0.798 |
| astronaut | 20 | H | 2776 | 0.667 |
| astronaut | 25 | L | 9904 | 0.893 |
| astronaut | 25 | M | 7696 | 0.804 |
| astronaut | 25 | H | 4000 | 0.661 |
| camera | 5 | L | 568 | 0.769 |
| camera | 5 | M | 392 | 0.681 |
| camera | 5 | H | 72 | 0.569 |
| camera | 10 | L | 1888 | 0.857 |
| camera | 10 | M | 1424 | 0.766 |
| camera | 10 | H | 672 | 0.631 |
| camera | 15 | L | 3880 | 0.877 |
| camera | 15 | M | 3016 | 0.785 |
| camera | 15 | H | 1480 | 0.652 |
| camera | 20 | L | 6584 | 0.879 |
| camera | 20 | M | 5048 | 0.797 |
| camera | 20 | H | 2776 | 0.666 |
| camera | 25 | L | 9904 | 0.891 |
| camera | 25 | M | 7696 | 0.804 |
| camera | 25 | H | 4000 | 0.656 |
| coffee | 5 | L | 568 | 0.770 |
| coffee | 5 | M | 392 | 0.715 |
| coffee | 5 | H | 72 | 0.553 |
| coffee | 10 | L | 1888 | 0.852 |
| coffee | 10 | M | 1424 | 0.771 |
| coffee | 10 | H | 672 | 0.633 |
| coffee | 15 | L | 3880 | 0.872 |
| coffee | 15 | M | 3016 | 0.800 |
| coffee | 15 | H | 1480 | 0.652 |
| coffee | 20 | L | 6584 | 0.880 |
| coffee | 20 | M | 5048 | 0.793 |
| coffee | 20 | H | 2776 | 0.666 |
| coffee | 25 | L | 9904 | 0.888 |
| coffee | 25 | M | 7696 | 0.801 |
| coffee | 25 | H | 4000 | 0.662 |

Averaged over the three images: **ECC L 0.85, M 0.77, H 0.63** (range 0.55-0.89), against about 0.5 for an unsteered code. The free bits grow quadratically with the version, but the share of agreeing modules saturates, because the message and ECC bits of each block stay fixed and blocks holding the message have almost no free bits. That is the information-theoretic floor (Section 6).

### E7 · Spending the error-correction budget

Pass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat | ΔE | SSIM |
|---|---|---|---|---|---|---|---|---|---|
| astronaut ECC H budget 0.0 | 0.75 | 0.75 | 0.00 | 0.75 | 0.00 | 0.00 | 1.00 | 11.15 | 0.41 |
| astronaut ECC H budget 0.25 | 0.62 | 0.75 | 0.00 | 0.75 | 0.00 | 0.00 | 1.00 | 10.57 | 0.45 |
| astronaut ECC H budget 0.5 | 0.62 | 0.62 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 9.93 | 0.49 |
| astronaut ECC H budget 0.75 | 0.62 | 0.62 | 0.00 | 0.38 | 0.00 | 0.00 | 0.75 | 9.34 | 0.53 |
| astronaut ECC H budget 1.0 | 0.38 | 0.38 | 0.00 | 0.00 | 0.00 | 0.00 | 0.62 | 8.64 | 0.59 |
| rocket ECC H budget 0.0 | 1.00 | 1.00 | 0.25 | 1.00 | 0.25 | 0.38 | 0.88 | 11.38 | 0.16 |
| rocket ECC H budget 0.25 | 1.00 | 1.00 | 0.25 | 1.00 | 0.12 | 0.38 | 1.00 | 10.85 | 0.21 |
| rocket ECC H budget 0.5 | 1.00 | 1.00 | 0.25 | 1.00 | 0.00 | 0.00 | 1.00 | 10.35 | 0.26 |
| rocket ECC H budget 0.75 | 1.00 | 1.00 | 0.25 | 0.88 | 0.00 | 0.00 | 1.00 | 9.84 | 0.32 |
| rocket ECC H budget 1.0 | 0.75 | 0.75 | 0.12 | 0.25 | 0.00 | 0.00 | 0.75 | 9.16 | 0.38 |

Spending the full budget of an ECC H code improves ΔE by only about 2.5 units and SSIM by about 0.2, but costs one to three captures for every reader, because the camera also needs that budget. **The budget is better kept for the camera**, unless the target is a single, sharp, close-up reader such as WeChat at a 25 % spend.

### E8 · Colour

Pass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat |
|---|---|---|---|---|---|---|---|
| isoluminant (BT.709) colour #00b300 on grey; bt601 sees ΔY=0.090 | 0.25 | 0.00 | 0.12 | 0.62 | 0.62 | 0.50 | 0.75 |
| isoluminant (BT.709) colour #00b300 on grey; zxing sees ΔY=0.151 | 0.25 | 0.00 | 0.12 | 0.62 | 0.62 | 0.50 | 0.75 |
| grey ΔY=0.1 | 0.50 | 0.00 | 0.25 | 0.62 | 0.62 | 0.50 | 0.75 |
| blue dark / yellow light, ΔY601=0.1 | 0.50 | 0.00 | 0.25 | 0.62 | 0.62 | 0.62 | 0.75 |
| grey ΔY=0.2 | 0.62 | 0.25 | 0.62 | 0.62 | 0.88 | 0.75 | 1.00 |
| blue dark / yellow light, ΔY601=0.2 | 0.75 | 0.25 | 0.50 | 0.62 | 0.88 | 0.62 | 1.00 |
| red on black (classic 'invisible' red) | 0.62 | 0.75 | 0.62 | 0.88 | 0.75 | 0.75 | 1.00 |
| blue on black | 0.50 | 0.50 | 0.50 | 0.75 | 0.62 | 0.62 | 1.00 |

A colour with the same human luminance (BT.709) as the grey background shows only ΔY 0.09 (BT.601) to 0.15 (ZXing weights) to a scanner. It behaves like an equally contrasted grey code, and it is highly visible to people because it differs in hue. Blue/yellow pairs read exactly like grey pairs of the same BT.601 contrast. Red on black (a classic "invisible" trick) and blue on black decode as ordinary contrast codes. **There is no colour channel that scanners see and people do not**: both are dominated by green. Colour is a free *aesthetic* choice, as long as the grey contrast is kept, which is exactly what hue-preserving modulation does.

### E9 · The frontier: least visible code a high-end reader still reads

Preset `ghost` (QArt, hue-preserving circular cores, circular finders, ECC H). The optimiser goal: WeChat reads every close-up capture and zxing-cpp at least 80 %.

Captures: original + the 5 close-up ('near') scenarios.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat | ΔE | SSIM | changed | core | data margin | finder margin |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| astronaut | 0.83 | 0.83 | 0.00 | 0.17 | 0.00 | 0.00 | 1.00 | 6.13 | 0.565 | 0.24 | 0.45 | 0.260 | 0.169 |
| coffee | 0.83 | 0.50 | 0.00 | 0.33 | 0.00 | 0.00 | 1.00 | 7.22 | 0.518 | 0.27 | 0.45 | 0.220 | 0.169 |
| chelsea | 0.83 | 0.50 | 0.00 | 0.33 | 0.00 | 0.00 | 1.00 | 3.79 | 0.613 | 0.26 | 0.45 | 0.164 | 0.113 |
| rocket | 0.83 | 0.17 | 0.00 | 0.00 | 0.00 | 0.00 | 1.00 | 3.32 | 0.538 | 0.25 | 0.45 | 0.134 | 0.075 |
| camera | 0.83 | 0.50 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 4.52 | 0.575 | 0.30 | 0.60 | 0.145 | 0.141 |
| immunohistochemistry | 0.83 | 0.33 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 4.00 | 0.640 | 0.25 | 0.45 | 0.183 | 0.141 |

Figures: `research/figures/e9_*.png`. Mean ΔE of **3.3-7.2** means most of the image is untouched or changed below the just-noticeable level (24-30 % of pixels change by more than ΔE 3), with faint dots and faint ring finders. Dark and evenly lit pictures (*rocket*, *chelsea*) go furthest, because there the picture already supplies most dark modules and the threshold margin can be smallest.

### E9b · Other goals: the price of far captures

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat | ΔE | SSIM | met |
|---|---|---|---|---|---|---|---|---|---|---|
| astronaut: standard: zx>=0.85 | 0.88 | 0.62 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 12.35 | 0.417 | True |
| astronaut: standard: zx+rx all | 0.88 | 0.62 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 13.59 | 0.404 | False |
| astronaut: standard: wechat all | 0.88 | 0.62 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 12.35 | 0.417 | True |
| coffee: standard: zx>=0.85 | 0.75 | 0.75 | 0.00 | 0.62 | 0.00 | 0.00 | 1.00 | 17.14 | 0.315 | False |
| coffee: standard: zx+rx all | 0.75 | 0.75 | 0.00 | 0.62 | 0.00 | 0.00 | 1.00 | 17.14 | 0.315 | False |
| coffee: standard: wechat all | 0.75 | 0.75 | 0.00 | 0.62 | 0.00 | 0.00 | 1.00 | 17.14 | 0.315 | False |
| rocket: standard: zx>=0.85 | 0.50 | 0.75 | 0.00 | 0.62 | 0.00 | 0.00 | 0.88 | 8.07 | 0.434 | False |
| rocket: standard: zx+rx all | 0.50 | 0.75 | 0.00 | 0.62 | 0.00 | 0.00 | 0.88 | 8.07 | 0.434 | False |
| rocket: standard: wechat all | 0.50 | 0.75 | 0.00 | 0.75 | 0.00 | 0.00 | 1.00 | 13.29 | 0.175 | False |

When the goal includes the far captures (3-4 px/module), the same pictures need roughly **twice the ΔE (8-17)**, and some goals cannot be met at all within the search range. Capture distance, not the decoder, is the dominant constraint.

### E10 · Transparent overlay

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat |
|---|---|---|---|---|---|---|---|
| overlay on white | 0.75 | 0.62 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 |
| overlay on astronaut | 0.50 | 0.50 | 0.00 | 0.38 | 0.00 | 0.00 | 0.62 |
| overlay on coffee | 0.62 | 0.50 | 0.00 | 0.50 | 0.00 | 0.00 | 0.75 |
| overlay on camera | 0.62 | 0.62 | 0.00 | 0.62 | 0.00 | 0.00 | 0.75 |
| overlay on hubble_deep_field | 0.75 | 0.50 | 0.00 | 0.25 | 0.00 | 0.00 | 0.38 |

A dot-only overlay (core 0.33, black) works on white, and over photographs it degrades in proportion to how many of the picture's own dark pixels compete with the dots. An overlay that does not know its background is always weaker than embedding into a known picture, which can adapt each module.

### E11 · Inverted and mirrored symbols

Pass rate = fraction of 8 captures (original + 7 simulated) decoded correctly.

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat |
|---|---|---|---|---|---|---|---|
| normal | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 |
| inverted (light on dark) | 1.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| mirrored | 1.00 | 1.00 | 1.00 | 1.00 | 1.00 | 0.88 | 1.00 |
| inverted + mirrored | 1.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |

Every reader handles mirrored codes. Only zxing-cpp (with `try_invert`) reads inverted ones. Light-on-dark designs therefore limit the audience to a subset of scanners. iOS and recent Android camera apps are reported to read inverted codes, but we could not verify that here.

### E12 · Flicker

| margin | built-in decoders reading A (of 3) | reading B | reading the average | ΔE of average vs picture |
|---|---|---|---|---|
| 0.08 | 0 | 0 | 0 | 1.56 |
| 0.15 | 1 | 0 | 0 | 1.74 |
| 0.3 | 2 | 0 | 0 | 2.42 |

The average frame stays almost invisible (mean ΔE 1.6-2.4), and frame A decodes at margin ≥ 0.15. Frame B, the luminance complement, decodes for none of the readers: complementing around a *picture* does not give a clean inverted code, because finder rings and modules clip. A usable flicker design should instead alternate two *valid* codes, or a code with the bare picture. The approach also needs a display of 100 Hz or more and a capture exposure shorter than one frame. As planned, this is only an exploration.

### E13 · More, smaller modules

| variant | zxcpp | rxing | quirc | zbar | ocv | ocv-ar | wechat | ΔE | SSIM | met | core |
|---|---|---|---|---|---|---|---|---|---|---|---|
| coffee v5 (37 modules, 17px) | 0.83 | 0.83 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 8.29 | 0.621 | True | 0.45 |
| coffee v7 (45 modules, 14px) | 0.83 | 0.50 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 7.99 | 0.523 | True | 0.60 |
| coffee v10 (57 modules, 12px) | 0.83 | 1.00 | 0.00 | 0.00 | 0.00 | 0.00 | 1.00 | 6.30 | 0.522 | True | 0.45 |
| coffee v14 (73 modules, 9px) | 0.83 | 0.67 | 0.00 | 0.50 | 0.00 | 0.00 | 1.00 | 9.45 | 0.415 | True | 0.45 |
| coffee v18 (89 modules, 8px) | 0.83 | 1.00 | 0.00 | 0.67 | 0.00 | 0.00 | 0.83 | 13.67 | 0.281 | False | 0.60 |
| coffee v24 (113 modules, 6px) | 1.00 | 1.00 | 0.00 | 0.33 | 0.00 | 0.00 | 0.83 | 7.20 | 0.382 | False | 0.45 |

The 'near' captures resample every design to 5-6 px per module, so this isolates the effect of *granularity* rather than of camera distance (at a fixed distance, more modules also means fewer pixels per module, which E2 already prices). Visibility falls from v5 to a sweet spot around **v10 (57 modules, ΔE 6.3)**. It rises again beyond v14, because at a fixed 35-byte payload every extra block adds message-free but ECC-heavy codewords, and because WeChat's detector starts to miss very dense symbols (v18 and v24 fail its goal). For URL-sized payloads, **versions 8-12** are the practical optimum.

## 6. Discussion: where the limit is

**What must remain.** Taken together, E1-E5 show that a high-end reader needs only three things:

1. A finder *appearance* at three corners. For ratio readers this means concentric rings of sufficient contrast. WeChat accepts faint or dotted rings.
2. The format bits.
3. A small patch at each module centre whose grey lies on the correct side of the local mean.

Everything else (module bodies, timing patterns, alignment patterns, separators, remainder bits, the quiet zone, and all colour) is free.

**The information floor.** The message and its Reed-Solomon parity fix every data module of the blocks that hold the message. The free bits can pin at most as many modules as there are free bits, so some fraction of module centres must always be *corrected* against the picture. QArt pushes the corrected share down to 11-45 % (E6). The renderer then makes each correction as small as possible in area (core), in luminance (margin past the local threshold) and in colour (hue kept). The remaining visibility is the information the code carries, made just barely visible to a camera.

**Recipe (what `ghost` + `optimize` does):**

1. Use the shortest payload, ECC L-M if the capture will be close and sharp or H if not, and the highest version the capture resolution allows (≥ 5 px/module at the intended distance).
2. Steer the free bits to the picture (QArt) and pick the mask that best matches it.
3. Draw only cores of 0.33-0.45 at module centres, as circles, and change only luminance, against a local-mean threshold estimate refined on the finished image.
4. Skip timing patterns, separators, remainder bits and (for zxing-cpp and WeChat) alignment patterns. Keep the format bits.
5. Use circular finder rings with hue-preserving low contrast. For WeChat-class readers, lower the contrast further or draw the finders as dots.
6. Let the picture run into a 1-2 module quiet zone.
7. Bisect contrast against the decoders and captures you care about, and accept the visibility that far captures demand.

**Readers differ by an order of magnitude.** The legacy ratio readers (quirc, OpenCV, partly ZBar) fail on almost every picture-embedded design. zxing-cpp and Java ZXing sit in the middle. WeChat's learned detector and super-resolution make it dramatically more tolerant. Modern phone camera apps use learned detectors as well, so designs tuned for zxing-cpp plus WeChat are a reasonable proxy for "the best scanners". Designs meant for *every* reader must stay much closer to a plain QR code.

## 7. Limitations and next steps

* Captures are simulated. Real cameras add defocus that varies across the frame, motion blur, rolling shutter, automatic exposure and tone mapping, and print or screen effects (dot gain, moiré). The simulator brackets these effects but does not model them physically.
* iOS Vision and Google ML Kit were not tested. To test on real phones: print or display the `research/figures` images and scan them with each app at 10, 20 and 40 cm. The optimiser accepts any external decoder, so a phone-in-the-loop adapter (for example over adb) fits the same hook.
* The threshold model is a box mean. Readers that binarise with Otsu or with a learned model may differ, so the optimiser's measured scans, not the model, are the final judge.
* The optimiser bisects scalar contrast scales. Per-module adaptive margins (raising contrast only where the scanners fail) are a natural extension.

## 8. Reproduce

```sh
cargo build --release                               # builds target/release/holly-qr
pip install zxing-cpp pyzbar opencv-contrib-python-headless==4.10.0.84 scikit-image
sudo apt install libzbar0                           # ZBar for the bench
research/harness/fetch_models.sh                    # WeChat CNN models (Apache-2.0)
python3 -c "import skimage.data as d, skimage.io as io; [io.imsave(f'research/work/img/{n}.png', getattr(d, n)()) for n in ['astronaut','coffee','chelsea','rocket','camera','hubble_deep_field','immunohistochemistry']]"
cd research/harness && python3 experiments.py all && python3 build_paper.py
```

## References

1. ISO/IEC 18004:2015, *QR Code bar code symbology specification*.
2. R. Cox, "QArt Codes", 2012. https://research.swtch.com/qart
3. H.-K. Chu, C.-S. Chang, R.-R. Lee, N. J. Mitra, "Halftone QR Codes", *ACM Trans. Graph.* 32(6) (SIGGRAPH Asia), 2013. https://doi.org/10.1145/2508363.2508408
4. G. J. Garateguy, G. R. Arce, D. L. Lau, O. P. Villarreal, "QR Images: Optimized Image Embedding in QR Codes", *IEEE Trans. Image Processing* 23(7), 2014.
5. M. Xu, H. Su, Y. Li, X. Li, J. Liao, J. Niu, P. Lv, B. Zhou, "Stylized Aesthetic QR Code", *IEEE Trans. Multimedia* 21(8), 2019.
6. H. Su, J. Niu, X. Liu, Q. Li, J. Wan, M. Xu, T. Ren, "ArtCoder: An End-to-end Method for Generating Scanning-robust Stylized QR Codes", *CVPR* 2021.
7. J.-W. Liao et al., "DiffQRCoder: Diffusion-based Aesthetic QR Code Generation with Scanning Robustness Guided Iterative Refinement", arXiv:2409.06355, 2024. https://arxiv.org/abs/2409.06355
8. Monster Labs, "QR Code Monster" ControlNet for Stable Diffusion, 2023 (Hugging Face model card).
9. A. Wang, C. Peng, O. Zhang, G. Shen, B. Zeng, "InFrame: Multiflexing Full-Frame Visible Communication Channel for Humans and Devices", *HotNets* 2014.
10. T. Li, C. An, X. Xiao, A. T. Campbell, X. Zhou, "Real-Time Screen-Camera Communication Behind Any Scene" (HiLight), *MobiSys* 2015.
11. G. Wu, X. Liu, J. Jia, X. Cui, G. Zhai, "Text2QR: Harmonizing Aesthetic Customization and Scanning Robustness for Text-Guided QR Code Generation", *CVPR* 2024, arXiv:2403.06452.
12. S. van der Walt et al., "scikit-image: image processing in Python", *PeerJ* 2:e453, 2014. Data module: https://scikit-image.org/docs/stable/api/skimage.data.html
13. J. Duda, "Embedding grayscale halftone pictures in QR Codes using Correction Trees", arXiv:1211.1572, 2012.
14. Decoders: zxing-cpp https://github.com/zxing-cpp/zxing-cpp · ZXing https://github.com/zxing/zxing · rxing https://github.com/rxing-core/rxing · quirc https://github.com/dlbeer/quirc (rqrr port) · ZBar https://github.com/mchehab/zbar · OpenCV https://opencv.org · WeChat QR models (Apache-2.0) https://github.com/WeChatCV/opencv_3rdparty/tree/wechat_qrcode
15. Nayuki, "QR Code generator library" (qrcodegen), used as the reference encoder in tests. https://www.nayuki.io/page/qr-code-generator-library

## Appendix: knowledge graph

`research/knowledge-graph.json` links each scanner stage → the techniques that exploit it → the toolkit knobs that control them → the experiment that measured them → the finding. `build_paper.py` renders it below.

```mermaid
graph LR
  S1["Grey conversion"]
  S2["Local binarisation"]
  S3["Finder detection"]
  S4["Grid fit"]
  S5["Module sampling"]
  S6["Format/version read"]
  S7["Reed-Solomon correction"]
  S8["Bitstream parse"]
  T_qart("QArt free-bit steering")
  T_core("Centre-core halftone")
  T_lum("Hue-preserving luminance modulation")
  T_contrast("Low contrast")
  T_colour("Colour / luma-model tricks")
  T_budget("Spend ECC budget on picture")
  T_finder("Finder disguise (rings, low contrast, no separator)")
  T_strip("Drop timing/alignment/remainder")
  T_quiet("Picture in quiet zone")
  T_shape("Module shapes (dots, diamonds)")
  T_transp("Transparent overlay")
  T_invert("Inversion / mirroring")
  T_flicker("Complementary-frame flicker")
  T_version("More, smaller modules")
  T_gen("Generative (diffusion/ControlNet)")
  T_opt("Goal-driven optimiser")
  K_qart[/"qart, min_version, ecc, mask"/]
  K_core[/"data.core, data.shape, data.feather"/]
  K_margin[/"data.margin, data.color, luma, threshold_window"/]
  K_ink[/"dark, light, *.color=ink"/]
  K_budget[/"error_budget"/]
  K_finder[/"finder.{shape,margin,geometry,draw_light}, alignment.*"/]
  K_roles[/"timing.enabled, format.enabled, alignment.module.enabled"/]
  K_quiet[/"quiet_zone, quiet, quiet_lighten"/]
  K_transp[/"transparent, preset overlay"/]
  K_invert[/"invert, mirror"/]
  K_anim[/"command animate"/]
  K_opt[/"command optimize, goal.{min_rate,cores,external}, scenarios"/]
  E1{{"Contrast floor"}}
  E2{{"Core size"}}
  E3{{"Finder disguises"}}
  E4{{"Required function patterns"}}
  E5{{"Quiet zone"}}
  E6{{"QArt agreement"}}
  E7{{"Error budget"}}
  E8{{"Colour"}}
  E9{{"Optimiser frontier"}}
  E10{{"Transparent overlay"}}
  E11{{"Invert / mirror"}}
  E12{{"Flicker"}}
  E13{{"Module count"}}
  F_wechat_contrast>"WeChat CNN reads 2-4 % luminance contrast in clean captures; classic readers need ~8-14 %"]
  F_light_kills>"Uneven light + reduced exposure is what breaks low-contrast codes, for every reader"]
  F_core_res>"Centre cores of 0.25-0.4 module work at >=5 px/module; far captures (3 px) need >=0.5"]
  F_cnn_finder>"WeChat detects finders by appearance: no separator, module-drawn or faint rings still read; ratio-based readers fail"]
  F_format>"Format info is the one structure no reader can do without"]
  F_timing>"Timing patterns are only used by quirc; alignment mainly by OpenCV"]
  F_quiet>"Quiet zone can be the picture and as small as 1 module for modern readers"]
  F_qart>"QArt makes 55-89 % of data modules agree with the picture for free (more at ECC L, higher versions)"]
  F_budget>"Spending ECC on the picture buys little fidelity and costs robustness fast"]
  F_colour>"No free lunch from colour: scanners and eyes both weight green; isoluminant hues give <=0.15 grey contrast"]
  F_frontier>"Optimised codes reach mean ΔE 3.3-7.2 (SSIM 0.52-0.64) while WeChat reads every close-up capture"]
  F_invert>"Only zxing-cpp reads inverted codes; all read mirrored"]
  F_flicker>"Flicker averages to near-invisible (ΔE<2.5) but needs >=100 Hz display; complement frame does not decode"]
  F_info>"Hard floor: message+ECC fix most modules; only module centres, finders and format bits must carry signal"]
  D_zxcpp[("zxing-cpp (built in)")]
  D_rxing[("rxing / Java ZXing (built in)")]
  D_quirc[("quirc / rqrr (built in)")]
  D_zbar[("ZBar (bench)")]
  D_ocv[("OpenCV QRCodeDetector (+Aruco) (bench)")]
  D_wechat[("WeChat CNN (bench, optimiser via external hook)")]
  T_lum -->|exploits| S1
  T_colour -->|exploits| S1
  T_contrast -->|exploits| S2
  T_lum -->|exploits| S2
  T_core -->|exploits| S5
  T_shape -->|exploits| S5
  T_qart -->|exploits| S8
  T_qart -->|exploits| S7
  T_budget -->|exploits| S7
  T_finder -->|exploits| S3
  T_strip -->|exploits| S4
  T_quiet -->|exploits| S3
  T_invert -->|exploits| S2
  T_flicker -->|exploits| S1
  T_version -->|exploits| S5
  T_transp -->|exploits| S5
  T_opt -->|combines| T_qart
  T_opt -->|combines| T_lum
  T_opt -->|combines| T_core
  T_opt -->|combines| T_finder
  K_qart -->|controls| T_qart
  K_qart -->|controls| T_version
  K_core -->|controls| T_core
  K_core -->|controls| T_shape
  K_margin -->|controls| T_lum
  K_ink -->|controls| T_contrast
  K_ink -->|controls| T_colour
  K_budget -->|controls| T_budget
  K_finder -->|controls| T_finder
  K_roles -->|controls| T_strip
  K_quiet -->|controls| T_quiet
  K_transp -->|controls| T_transp
  K_invert -->|controls| T_invert
  K_anim -->|controls| T_flicker
  K_opt -->|controls| T_opt
  E1 -->|measures| T_contrast
  E2 -->|measures| T_core
  E2 -->|measures| T_shape
  E3 -->|measures| T_finder
  E4 -->|measures| T_strip
  E5 -->|measures| T_quiet
  E6 -->|measures| T_qart
  E7 -->|measures| T_budget
  E8 -->|measures| T_colour
  E9 -->|measures| T_opt
  E10 -->|measures| T_transp
  E11 -->|measures| T_invert
  E12 -->|measures| T_flicker
  E13 -->|measures| T_version
  E1 -->|found| F_wechat_contrast
  E1 -->|found| F_light_kills
  E2 -->|found| F_core_res
  E3 -->|found| F_cnn_finder
  E4 -->|found| F_format
  E4 -->|found| F_timing
  E5 -->|found| F_quiet
  E6 -->|found| F_qart
  E7 -->|found| F_budget
  E8 -->|found| F_colour
  E9 -->|found| F_frontier
  E11 -->|found| F_invert
  E12 -->|found| F_flicker
  E6 -->|found| F_info
  D_wechat -->|uses| S3
  D_quirc -->|uses| S4
  D_ocv -->|uses| S4
  D_zxcpp -->|uses| S2
  F_cnn_finder -->|about| D_wechat
  F_timing -->|about| D_quirc
  F_invert -->|about| D_zxcpp
```

| technique | exploits stage | knobs | measured in | finding |
|---|---|---|---|---|
| QArt free-bit steering | Bitstream parse, Reed-Solomon correction | `qart, min_version, ecc, mask` | E6 | QArt makes 55-89 % of data modules agree with the picture for free (more at ECC L, higher versions); Hard floor: message+ECC fix most modules; only module centres, finders and format bits must carry signal |
| Centre-core halftone | Module sampling | `data.core, data.shape, data.feather` | E2 | Centre cores of 0.25-0.4 module work at >=5 px/module; far captures (3 px) need >=0.5 |
| Hue-preserving luminance modulation | Grey conversion, Local binarisation | `data.margin, data.color, luma, threshold_window` | - | - |
| Low contrast | Local binarisation | `dark, light, *.color=ink` | E1 | WeChat CNN reads 2-4 % luminance contrast in clean captures; classic readers need ~8-14 %; Uneven light + reduced exposure is what breaks low-contrast codes, for every reader |
| Colour / luma-model tricks | Grey conversion | `dark, light, *.color=ink` | E8 | No free lunch from colour: scanners and eyes both weight green; isoluminant hues give <=0.15 grey contrast |
| Spend ECC budget on picture | Reed-Solomon correction | `error_budget` | E7 | Spending ECC on the picture buys little fidelity and costs robustness fast |
| Finder disguise (rings, low contrast, no separator) | Finder detection | `finder.{shape,margin,geometry,draw_light}, alignment.*` | E3 | WeChat detects finders by appearance: no separator, module-drawn or faint rings still read; ratio-based readers fail |
| Drop timing/alignment/remainder | Grid fit | `timing.enabled, format.enabled, alignment.module.enabled` | E4 | Format info is the one structure no reader can do without; Timing patterns are only used by quirc; alignment mainly by OpenCV |
| Picture in quiet zone | Finder detection | `quiet_zone, quiet, quiet_lighten` | E5 | Quiet zone can be the picture and as small as 1 module for modern readers |
| Module shapes (dots, diamonds) | Module sampling | `data.core, data.shape, data.feather` | E2 | Centre cores of 0.25-0.4 module work at >=5 px/module; far captures (3 px) need >=0.5 |
| Transparent overlay | Module sampling | `transparent, preset overlay` | E10 | - |
| Inversion / mirroring | Local binarisation | `invert, mirror` | E11 | Only zxing-cpp reads inverted codes; all read mirrored |
| Complementary-frame flicker | Grey conversion | `command animate` | E12 | Flicker averages to near-invisible (ΔE<2.5) but needs >=100 Hz display; complement frame does not decode |
| More, smaller modules | Module sampling | `qart, min_version, ecc, mask` | E13 | - |
| Generative (diffusion/ControlNet) | - | - | - | - |
| Goal-driven optimiser | - | `command optimize, goal.{min_rate,cores,external}, scenarios` | E9 | Optimised codes reach mean ΔE 3.3-7.2 (SSIM 0.52-0.64) while WeChat reads every close-up capture |
