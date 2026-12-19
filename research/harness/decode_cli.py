"""External-decoder adapter for `holly-qr optimize` goals:
   {"external": [{"name": "wechat", "cmd": ["python3", "research/harness/decode_cli.py", "wechat"]}]}
Prints the decoded text, exit 0; exit 1 if unreadable."""
import sys, cv2, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import decoders
name, path = sys.argv[1], sys.argv[2]
t = decoders.DECODERS[name](cv2.imread(path, cv2.IMREAD_COLOR))
if t:
    print(t)
    sys.exit(0)
sys.exit(1)
