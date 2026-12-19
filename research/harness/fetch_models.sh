#!/bin/sh
# WeChat QR CNN models (Apache-2.0, https://github.com/WeChatCV/opencv_3rdparty/tree/wechat_qrcode)
set -e
d="$(dirname "$0")/../work/models"; mkdir -p "$d"
for f in detect.prototxt detect.caffemodel sr.prototxt sr.caffemodel; do
  curl -sSfL -o "$d/$f" "https://raw.githubusercontent.com/WeChatCV/opencv_3rdparty/wechat_qrcode/$f"
done
echo "models in $d"
