### E4 · Which function patterns do decoders actually need?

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
