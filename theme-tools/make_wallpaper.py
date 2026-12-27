"""生成符合比亚迪主题编辑器（BYD Theme Studio）横屏规格的动态壁纸 + 预览图。

规格（来自 openplatform.byd.com 文档 id=355）：
  壁纸视频 横屏: 2560*1440px, 24-30FPS, 建议 <10s(上限 20s), MP4 不带音频
  封面/手机预览图 横屏: 640*360px, png/jpg, <=200KB
  主题预览图 横屏: 1600*900px, png/jpg, <=1MB

用法:
  python theme-tools/make_wallpaper.py [--seconds 10] [--fps 30] [--out theme-tools/out]
需要: python3.11 + numpy + pillow；编码用 ffmpeg（PATH 或 DLINK_FFMPEG 指定）
"""
from __future__ import annotations

import argparse
import math
import os
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image

W, H = 2560, 1440
LW, LH = 640, 360  # 低分辨率渲染再双三次放大（光晕/丝带都是低频）
FPS = 30
SECONDS = 10.0

FFMPEG = os.environ.get(
    "DLINK_FFMPEG",
    r"C:/Users/z/AppData/Local/hermes/tools/ffmpeg-9.0.1-win32-x64/bin/ffmpeg.exe",
)

# 调色板（与 dlink-desktop 桌面一致）
BG_TOP = np.array([0x0B, 0x14, 0x20], dtype=np.float32)
BG_BOT = np.array([0x03, 0x05, 0x09], dtype=np.float32)
C_BLUE = np.array([0x2E, 0x8B, 0xFF], dtype=np.float32)
C_CYAN = np.array([0x37, 0xD3, 0xF2], dtype=np.float32)
C_TEAL = np.array([0x1F, 0xBF, 0x9A], dtype=np.float32)
C_VIOLET = np.array([0x8C, 0x6C, 0xFF], dtype=np.float32)
C_WARM = np.array([0xFF, 0xA8, 0x4D], dtype=np.float32)

# 统一归一到 0..1（tonemap 按物理亮度算，0..255 会被 1-exp 直接打到满白）
for _c in (BG_TOP, BG_BOT, C_BLUE, C_CYAN, C_TEAL, C_VIOLET, C_WARM):
    _c /= 255.0

_x = np.linspace(0.0, 1.0, LW, dtype=np.float32)[None, :]
_y = np.linspace(0.0, 1.0, LH, dtype=np.float32)[:, None]
# 以高度为 1 的等比例坐标（横屏 16:9）
X = _x * (16.0 / 9.0)
Y = _y


def base_bg(_t: float) -> np.ndarray:
    """竖向渐变底。"""
    g = np.clip(Y, 0, 1)[..., None]
    img = np.empty((LH, LW, 3), dtype=np.float32)
    img[:] = BG_TOP[None, None, :] * (1 - g) + BG_BOT[None, None, :] * g
    return img


def add_blob(img: np.ndarray, cx: float, cy: float, r: float, color: np.ndarray, gain: float):
    d2 = (X - cx) ** 2 + (Y - cy) ** 2
    wgt = np.exp(-d2 / (r * r)).astype(np.float32) * gain
    img += wgt[..., None] * color[None, None, :]


def add_ribbon(img: np.ndarray, base_y: float, amp: float, freq: float, phase: float, t: float,
               width: float, color: np.ndarray, gain: float, tilt: float = 0.0):
    yk = base_y + amp * np.sin(2 * math.pi * (freq * X + 0.12 * t) + phase) \
        + 0.45 * amp * np.sin(2 * math.pi * (2.3 * freq * X - 0.2 * t) + phase * 1.7) + tilt * (X - 8.0 / 9.0)
    d = Y - yk
    wgt = np.exp(-(d * d) / (width * width)).astype(np.float32) * gain
    img += wgt[..., None] * color[None, None, :]


def scene_aurora(t: float) -> np.ndarray:
    """场景 A：极光丝带（蓝/青/紫）。"""
    img = base_bg(t)
    add_blob(img, 0.6 + 0.15 * math.sin(t * 1.3), 0.3, 0.55, C_BLUE, 0.20)
    add_blob(img, 2.2 + 0.2 * math.cos(t * 1.1), 0.85, 0.6, C_TEAL, 0.10)
    specs = [
        (0.42, 0.085, 0.55, 0.3, 0.050, C_CYAN, 0.42, 0.02),
        (0.58, 0.075, 0.45, 1.8, 0.055, C_BLUE, 0.50, -0.03),
        (0.74, 0.065, 0.60, 3.1, 0.048, C_VIOLET, 0.38, 0.015),
        (0.88, 0.050, 0.50, 4.4, 0.040, C_CYAN, 0.28, -0.02),
        (0.26, 0.060, 0.40, 5.2, 0.045, C_TEAL, 0.22, 0.03),
    ]
    for i, (by, amp, freq, ph, wd, col, gain, tilt) in enumerate(specs):
        tt = t * (1.0 + 0.08 * i)
        add_ribbon(img, by, amp, freq, ph, tt, wd, col, gain, tilt)
    return img


def scene_ring(t: float) -> np.ndarray:
    """场景 B：能量环（旋转分段圆环 + 中心光核）。"""
    img = base_bg(t)
    cx, cy = 8.0 / 9.0 + 0.25 * math.sin(t * 0.9), 0.5
    add_blob(img, cx, cy, 0.50, C_BLUE, 0.16)
    dx = X - cx
    dy = Y - cy
    r = np.sqrt(dx * dx + dy * dy)
    th = np.arctan2(dy, dx)
    for k, (r0, wd, nseg, speed, col, gain) in enumerate([
        (0.30, 0.012, 6, 0.9, C_CYAN, 0.75),
        (0.40, 0.008, 10, -0.6, C_BLUE, 0.45),
        (0.52, 0.006, 4, 0.35, C_VIOLET, 0.28),
    ]):
        ring = np.exp(-((r - r0 * (1.0 + 0.02 * math.sin(t * 2.0))) / wd) ** 2)
        seg = 0.5 + 0.5 * np.cos(nseg * th + speed * t * 3.0 + k)
        img += (ring * (seg ** 2)).astype(np.float32)[..., None] * gain * col[None, None, :]
    add_blob(img, cx, cy, 0.06, C_CYAN, 0.9)
    add_blob(img, cx, cy, 0.16, C_BLUE, 0.35)
    # 扫光
    sweep = np.exp(-((X - (0.2 + 1.5 * t)) / 0.05) ** 2) * 0.10
    img += sweep[..., None] * C_BLUE[None, None, :]
    return img


def scene_stars(t: float, seed: int = 7) -> np.ndarray:
    """场景 C：星脉（粒子向外流动 + 径向光丝）。"""
    img = base_bg(t)
    cx, cy = 8.0 / 9.0 * 0.55, 0.52
    add_blob(img, cx, cy, 0.75, C_BLUE, 0.14)
    rng = np.random.default_rng(seed)
    n = 140
    ang = rng.uniform(0, 2 * math.pi, n)
    ph = rng.uniform(0, 1, n)
    spd = rng.uniform(0.25, 0.8, n)
    size = rng.uniform(0.006, 0.02, n)
    cols = rng.integers(0, 3, n)
    palette = [C_CYAN, C_BLUE, C_TEAL]
    acc = np.zeros((LH, LW, 3), dtype=np.float32)
    for i in range(n):
        rr = (ph[i] + spd[i] * t) % 1.0
        px = cx + math.cos(ang[i]) * rr * 1.3
        py = cy + math.sin(ang[i]) * rr * 0.85
        fade = math.sin(math.pi * rr) ** 1.5
        if fade <= 0.02:
            continue
        x0 = int(px / (16.0 / 9.0) * LW) - 4
        y0 = int(py * LH) - 4
        xs = slice(max(0, x0), min(LW, x0 + 9))
        ys = slice(max(0, y0), min(LH, y0 + 9))
        if xs.stop <= xs.start or ys.stop <= ys.start:
            continue
        gx = np.arange(xs.start, xs.stop)[None, :] + 0.5 - (px / (16.0 / 9.0) * LW)
        gy = np.arange(ys.start, ys.stop)[:, None] + 0.5 - (py * LH)
        g = np.exp(-(gx * gx + gy * gy) / (2 * (size[i] * LW / 2.2) ** 2)).astype(np.float32) * fade
        acc[ys, xs] += g[..., None] * palette[cols[i]][None, None, :]
    img += acc * 1.4
    # 径向细光丝
    for k in range(7):
        a = k * math.pi / 7 + 0.2 * math.sin(t * 0.8 + k)
        nx, ny = math.cos(a), math.sin(a)
        d = np.abs((X - cx) * (-ny) + (Y - cy) * nx)
        rib = np.exp(-(d / 0.006) ** 2) * np.exp(-((X - cx) * nx + (Y - cy) * ny).clip(0) * 2.2)
        img += rib.astype(np.float32)[..., None] * (0.16 * C_CYAN[None, None, :])
    return img


SCENES = [scene_aurora, scene_ring, scene_stars]


def compose(tglobal: float, total: float) -> np.ndarray:
    """把多个场景按时间排列并做 0.7s 淡入淡出交叉。"""
    n = len(SCENES)
    seg = total / n
    fade = 0.7
    # 找当前段
    idx = min(int(tglobal / seg), n - 1)
    local = tglobal - idx * seg
    cur = SCENES[idx](local)
    # 段末淡出到下一段
    if local > seg - fade and idx < n - 1:
        a = (local - (seg - fade)) / fade
        nxt = SCENES[idx + 1](0.0 + (local - (seg - fade)))
        cur = cur * (1 - a) + nxt * a
    # 段首从上一段淡入（由上一段的淡出承担；第 0 段做开场淡入）
    if idx == 0 and tglobal < fade:
        a = tglobal / fade
        cur = base_bg(0.0) * (1 - a) + cur * a
    return cur


def tonemap(img: np.ndarray, vig: np.ndarray) -> np.ndarray:
    img = img * vig
    # 轻微提亮 + 软肩，避免高光死白
    img = 1.0 - np.exp(-img * 1.25)
    return np.clip(img, 0, 1)


def to_u8(img: np.ndarray, rng: np.random.Generator, grain: float = 1.6) -> np.ndarray:
    noise = rng.normal(0.0, grain, size=(H, W, 1)).astype(np.float32)
    v = np.clip(img * 255.0 + noise, 0, 255).astype(np.uint8)
    return v


def render_frame(t: float, total: float, vig: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    lo = compose(t, total)
    lo = tonemap(lo, vig_lo)
    lo8 = np.clip(lo * 255.0, 0, 255).astype(np.uint8)
    im = Image.fromarray(lo8, "RGB").resize((W, H), Image.BICUBIC)
    hi = np.asarray(im, dtype=np.float32) / 255.0
    return to_u8(hi * (0.92 + 0.08 * vig_hi), rng)


def _vignette(h: int, w: int) -> np.ndarray:
    xs = np.linspace(0, 1, w, dtype=np.float32)[None, :]
    ys = np.linspace(0, 1, h, dtype=np.float32)[:, None]
    d = np.sqrt(((xs - 0.5) * 1.15) ** 2 + ((ys - 0.5) * 0.95) ** 2) / 0.72
    return (1.0 - 0.55 * np.clip(d, 0, 1) ** 2.2).astype(np.float32)[..., None]


vig_lo = _vignette(LH, LW)
vig_hi = _vignette(H, W)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--seconds", type=float, default=SECONDS)
    ap.add_argument("--fps", type=int, default=FPS)
    ap.add_argument("--out", default=str(Path(__file__).resolve().parent / "out"))
    ap.add_argument("--stills-only", action="store_true")
    args = ap.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    total = args.seconds
    frames = int(round(total * args.fps))
    rng = np.random.default_rng(1234)
    ff = FFMPEG if Path(FFMPEG).exists() else "ffmpeg"
    mp4 = out / "wallpaper_landscape_2560x1440.mp4"
    jpg = out / "preview_1600x900.jpg"
    png = out / "cover_640x360.png"

    cmd = [
        ff, "-y", "-loglevel", "error",
        "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(args.fps), "-i", "-",
        "-an", "-c:v", "libx264", "-preset", "medium", "-crf", "17",
        "-pix_fmt", "yuv420p", "-profile:v", "high", "-level", "5.0",
        "-g", str(args.fps * 2), "-movflags", "+faststart",
        "-metadata", "title=DiLink 5.0 style wallpaper (self-made)",
        str(mp4),
    ]
    proc = None
    if not args.stills_only:
        proc = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    stills = {int(0.6 * frames): jpg, int(0.42 * frames): png}
    for f in range(frames):
        t = f / args.fps
        arr = render_frame(t, total, vig_hi, rng)
        if proc:
            proc.stdin.write(arr.tobytes())
        if f in stills:
            im = Image.fromarray(arr, "RGB")
            if stills[f] == jpg:
                im.resize((1600, 900), Image.LANCZOS).save(jpg, quality=86, optimize=True)
            else:
                im.resize((640, 360), Image.LANCZOS).save(png, optimize=True)
        if f % 30 == 0:
            print(f"  frame {f}/{frames}", flush=True)
    if proc:
        proc.stdin.close()
        rc = proc.wait()
        print("ffmpeg rc:", rc)
    for p in (mp4, jpg, png):
        if p.exists():
            print(f"{p.name}: {p.stat().st_size/1024:.0f} KB")


if __name__ == "__main__":
    main()
