"""给 dlink-bridge --binder-cmd 用的假 binder 守护（协议与 dlink.binder.Daemon 相同）：
stdin 每行 "tx dev fid" / "ping" / "quit"；stdout 每行 "<status> <hexword>" / "pong"。
用于在 Windows/PC 上验证 Rust 侧常驻守护协议，不需要车机。
"""
import sys

TABLE = {
    "7 1014 1033543720": "429c0000",  # CAN  SOC 78.0f
    "5 1014 1033203771": "00000055",  # CAN  range 85
    "5 1009 876611608": "00000001",   # CAN  BMS charging=1
    "7 1014 1246777400": "429e0000",  # CANFD SOC 79.0f
    "5 1014 1246765118": "0000005a",  # CANFD range 90
    "7 1005 882901008": "41680000",   # CANFD kwh 14.5f
    "5 1009 876609560": "00000001",   # CANFD BMS charging=1
}

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    if line == "ping":
        print("pong", flush=True)
        continue
    if line == "quit":
        break
    word = TABLE.get(line)
    if word is None:
        print("-1 00000000", flush=True)
    else:
        print("0 " + word, flush=True)
