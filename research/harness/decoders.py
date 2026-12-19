"""External decoders for the research bench (the exe embeds zxing-cpp, rxing and rqrr).

  zxingcpp  - zxing-cpp Python binding (same core as the exe's, but its own image path)
  zbar      - ZBar via pyzbar (classic scan-line finder, used by many Linux/iOS-era apps)
  opencv    - cv2.QRCodeDetector (contour-based finder + its own sampler)
  opencv_aruco - cv2.QRCodeDetectorAruco (OpenCV >= 4.8, ArUco-style detector)
  wechat    - cv2.wechat_qrcode: CNN (SSD) detector + CNN super-resolution + ZXing-derived decoder.
              The closest open model of a modern "high-end" phone scanner.
"""
import os
import cv2
import numpy as np
import zxingcpp
from pyzbar import pyzbar

MODELS = os.environ.get("WECHAT_MODELS", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "work", "models"))
_wechat = None


def _wc():
    global _wechat
    if _wechat is None:
        m = lambda f: os.path.join(MODELS, f)
        _wechat = cv2.wechat_qrcode_WeChatQRCode(m("detect.prototxt"), m("detect.caffemodel"), m("sr.prototxt"), m("sr.caffemodel"))
    return _wechat


def _gray(img):
    return img if img.ndim == 2 else cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)


def d_zxingcpp(img):
    r = zxingcpp.read_barcodes(img, formats=zxingcpp.BarcodeFormat.QRCode, try_invert=True)
    return r[0].text if r else None


def d_zbar(img):
    r = pyzbar.decode(_gray(img), symbols=[pyzbar.ZBarSymbol.QRCODE])
    return r[0].data.decode("utf-8", "replace") if r else None


def d_opencv(img):
    t, _, _ = cv2.QRCodeDetector().detectAndDecode(img)
    return t or None


def d_opencv_aruco(img):
    t, _, _ = cv2.QRCodeDetectorAruco().detectAndDecode(img)
    return t or None


def d_wechat(img):
    res, _ = _wc().detectAndDecode(img)
    return res[0] if res else None


DECODERS = {"zxingcpp_py": d_zxingcpp, "zbar": d_zbar, "opencv": d_opencv, "opencv_aruco": d_opencv_aruco, "wechat": d_wechat}


def decode_all(img, names=None):
    _wc()  # fail loudly if the WeChat models are missing (run fetch_models.sh)
    out = {}
    for n, f in DECODERS.items():
        if names and n not in names:
            continue
        try:
            out[n] = f(img)
        except Exception as e:  # a crashing decoder counts as a miss
            out[n] = None
    return out


if __name__ == "__main__":
    import sys
    for p in sys.argv[1:]:
        print(p, decode_all(cv2.imread(p, cv2.IMREAD_COLOR)))
