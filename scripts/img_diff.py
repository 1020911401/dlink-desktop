"""对比两张 PNG 的像素差：python scripts/img_diff.py a.png b.png"""
import sys
import numpy as np
from PIL import Image

a = np.asarray(Image.open(sys.argv[1]).convert("RGB")).astype(float)
b = np.asarray(Image.open(sys.argv[2]).convert("RGB")).astype(float)
d = np.abs(a - b)
print(
    f"mean {d.mean():.3f} | p99 {np.percentile(d, 99):.1f} | max {d.max():.0f} | "
    f"px>12 {(d.max(2) > 12).mean() * 100:.2f}%"
)
