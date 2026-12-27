"""自动发现车机（无线 ADB 5555）并写入 dist/car_ip.txt。

发现手段（按顺序）：
  1. `adb mdns services`（mDNS 广播的 _adb._tcp，安卓 11+ 车机常见）
  2. 本机网卡所在 /24 + 常见车机/热点网段（192.168.10/1/31/43/137、172.20.10、10.10.0）全扫 TCP 5555
  3. 命中的地址逐个 `adb connect` 并用 getprop 确认（BYD 车型 / 安卓车机）

用法:
  python scripts/discover_car.py            # 详细输出
  python scripts/discover_car.py --quiet    # 只打印 IP（找不到不打印，退出码 1）
"""
from __future__ import annotations

import argparse
import concurrent.futures
import os
import re
import socket
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ADB = os.environ.get("ADB", r"C:/Users/z/projects/phone-agent/tools/platform-tools/adb.exe")
STATE = ROOT / "dist" / "car_ip.txt"

COMMON_NETS = [
    "192.168.10.", "192.168.1.", "192.168.31.", "192.168.43.", "192.168.137.",
    "192.168.0.", "172.20.10.", "10.10.0.",
]


def run(cmd: list[str], timeout: float = 8.0) -> str:
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)
        return (p.stdout or "") + (p.stderr or "")
    except Exception as e:  # noqa: BLE001
        return f"__ERR__ {e}"


def local_subnets() -> list[str]:
    """本机 IPv4 所在 /24 前缀（如 '10.10.0.'）。"""
    nets: set[str] = set()
    try:
        for info in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET):
            ip = info[4][0]
            if not ip.startswith("127."):
                nets.add(".".join(ip.split(".")[:3]) + ".")
    except Exception:  # noqa: BLE001
        pass
    # 默认路由出口地址
    try:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.connect(("8.8.8.8", 80))
        nets.add(".".join(s.getsockname()[0].split(".")[:3]) + ".")
        s.close()
    except Exception:  # noqa: BLE001
        pass
    return sorted(nets)


def mdns_candidates() -> list[str]:
    out = run([ADB, "mdns", "services"], timeout=6.0)
    ips: list[str] = []
    for line in out.splitlines():
        if "_adb" in line or "adb" in line.lower():
            m = re.search(r"(\d{1,3}(?:\.\d{1,3}){3}):(\d+)", line)
            if m:
                ips.append(f"{m.group(1)}:{m.group(2)}")
    return ips


def tcp_open(ip: str, port: int = 5555, t: float = 0.25) -> bool:
    s = socket.socket()
    s.settimeout(t)
    try:
        return s.connect_ex((ip, port)) == 0
    except Exception:  # noqa: BLE001
        return False
    finally:
        s.close()


def confirm(addr: str) -> str | None:
    """adb connect 并用 getprop 确认是车机；返回描述行。"""
    conn = run([ADB, "connect", addr], timeout=8.0)
    if "connected" not in conn.lower() and "already" not in conn.lower():
        return None
    model = run([ADB, "-s", addr, "shell", "getprop", "ro.product.model"], timeout=8.0).strip()
    brand = run([ADB, "-s", addr, "shell", "getprop", "ro.product.brand"], timeout=8.0).strip()
    proto = run([ADB, "-s", addr, "shell", "getprop", "ro.car.protocol"], timeout=8.0).strip()
    if model.startswith("__ERR__"):
        return None
    return f"{addr} | model={model or '?'} brand={brand or '?'} car.protocol={proto or '-'}"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--quiet", action="store_true")
    args = ap.parse_args()

    cands: list[str] = []
    for c in mdns_candidates():
        if c not in cands:
            cands.append(c)

    nets = local_subnets()
    scan_nets = sorted(set(nets) | set(COMMON_NETS))
    if not args.quiet:
        print("本机网段:", ", ".join(nets) or "(未知)")
        print("扫描网段:", ", ".join(n.rstrip('.') for n in scan_nets), f"({len(scan_nets)}×254 hosts, TCP 5555)")
    jobs = [(f"{net}{i}", 5555) for net in scan_nets for i in range(1, 255)]
    with concurrent.futures.ThreadPoolExecutor(256) as ex:
        for ip, ok in zip([j[0] for j in jobs], ex.map(lambda a: tcp_open(a[0]), jobs)):
            if ok and f"{ip}:5555" not in cands:
                cands.append(f"{ip}:5555")
    if not args.quiet:
        print("5555 开放:", ", ".join(cands) or "无")
    for desc in cands:
        info = confirm(desc)
        if info:
            ip = desc.split(":")[0]
            STATE.parent.mkdir(parents=True, exist_ok=True)
            STATE.write_text(ip + "\n", encoding="utf-8")
            if args.quiet:
                print(ip)
            else:
                print("找到车机:", info, f"\n已写入 {STATE}")
            return
    if not args.quiet:
        print("未发现车机。")
    sys.exit(0 if args.quiet and False else 1)


if __name__ == "__main__":
    main()
