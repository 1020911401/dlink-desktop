"""生成 Android 桌面图标（Pillow）：
- 传统图标 `ic_launcher.png`：圆角渐变底 + 白色 "DiLink"
- 自适应图标前景 `ic_launcher_foreground.png`：透明底 + 白色 "DiLink"（安全区 66/108）
- 背景色写在 `android/res/values/colors.xml`（#0A84FF 强调蓝）

产物在 `android/res/mipmap-*/`，由 `scripts/build_apk.py` 用 aapt2 编译进 APK。
用法：python scripts/make_icon.py
"""
from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "android" / "res"
FONT = Path("C:/Users/z/AppData/Local/Microsoft/Windows/Fonts/PingFangSC-Semibold.otf")
TEXT = "DiLink"

# 传统图标尺寸（mdpi..xxxhdpi）
LEGACY = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
# 自适应前景 108dp
FG = {"mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432}


def lerp(a: int, b: int, t: float) -> int:
    return int(round(a + (b - a) * t))


def gradient_bg(size: int) -> Image.Image:
    """对角渐变：左上深海军蓝 → 右下品牌蓝。"""
    img = Image.new("RGB", (size, size))
    px = img.load()
    c0 = (14, 27, 51)
    c1 = (10, 132, 255)
    for y in range(size):
        for x in range(size):
            t = (x + y) / (2 * (size - 1))
            px[x, y] = (lerp(c0[0], c1[0], t), lerp(c0[1], c1[1], t), lerp(c0[2], c1[2], t))
    # 左上角柔光
    glow = Image.new("L", (size, size), 0)
    gd = ImageDraw.Draw(glow)
    r = int(size * 0.55)
    gd.ellipse([-r // 2, -r // 2, r, r], fill=90)
    glow = glow.filter(ImageFilter.GaussianBlur(size * 0.18))
    white = Image.new("RGB", (size, size), (255, 255, 255))
    img = Image.composite(white, img, glow.point(lambda v: v // 3))
    return img


def text_layer(size: int, text: str, width_frac: float) -> Image.Image:
    """把文字按目标宽度画到透明层，水平垂直居中。"""
    layer = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    target_w = size * width_frac
    fs = int(target_w / 0.52)  # 估个起始字号，再按实测宽度回调
    font = ImageFont.truetype(str(FONT), fs)
    l, t, r, b = d.textbbox((0, 0), text, font=font)
    fs = int(fs * target_w / max(1, r - l))
    font = ImageFont.truetype(str(FONT), fs)
    l, t, r, b = d.textbbox((0, 0), text, font=font)
    d.text(((size - (r - l)) / 2 - l, (size - (b - t)) / 2 - t), text, font=font, fill=(255, 255, 255, 255))
    return layer


def legacy_icon(size: int) -> Image.Image:
    base = gradient_bg(size).convert("RGBA")
    base.alpha_composite(text_layer(size, TEXT, 0.56))
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, size - 1, size - 1], radius=int(size * 0.22), fill=255)
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.paste(base, (0, 0), mask)
    return out


def foreground(size: int) -> Image.Image:
    # 自适应图标前景：安全区中心 66/108；文字宽取 0.52*size 落在安全区内
    return text_layer(size, TEXT, 0.50)


def main() -> None:
    for dpi, px in LEGACY.items():
        p = RES / f"mipmap-{dpi}" / "ic_launcher.png"
        p.parent.mkdir(parents=True, exist_ok=True)
        legacy_icon(px).save(p)
        print("icon", p, legacy_icon(px).size)
    for dpi, px in FG.items():
        p = RES / f"mipmap-{dpi}" / "ic_launcher_foreground.png"
        p.parent.mkdir(parents=True, exist_ok=True)
        foreground(px).save(p)
        print("fg  ", p, foreground(px).size)
    anydpi = RES / "mipmap-anydpi-v26"
    anydpi.mkdir(parents=True, exist_ok=True)
    (anydpi / "ic_launcher.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@color/ic_launcher_bg" />\n'
        '    <foreground android:drawable="@mipmap/ic_launcher_foreground" />\n'
        "</adaptive-icon>\n",
        encoding="utf-8",
    )
    values = RES / "values"
    values.mkdir(parents=True, exist_ok=True)
    (values / "colors.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<resources>\n"
        '    <color name="ic_launcher_bg">#0A84FF</color>\n'
        "</resources>\n",
        encoding="utf-8",
    )
    print("done ->", RES)


if __name__ == "__main__":
    main()
