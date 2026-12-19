### E8 · Colour: scanners see one grey channel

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
