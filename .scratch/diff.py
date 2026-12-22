import glob, os, sys
import numpy as np
from PIL import Image
W, H = 2560, 1720
os.makedirs("png", exist_ok=True)
load = lambda f: np.fromfile(f, np.uint8).reshape(H, W, 4)
base = "in/px-main"
for side in ("px-rounded", "px-cards"):
    for f in sorted(glob.glob(f"{base}/*.raw")):
        n = os.path.basename(f)[:-4]; a, b = load(f), load(f"in/{side}/{n}.raw")
        d = np.abs(a.astype(int) - b.astype(int)).max(axis=2); ys, xs = np.nonzero(d)
        hist = {k: int((d >= k).sum()) for k in (1, 2, 3, 5, 10, 30)}
        print(side, n, "max", d.max(), "pixels>=", hist, "box", (xs.min(), ys.min(), xs.max(), ys.max()) if len(xs) else None, flush=True)
        if d.max():
            Image.fromarray(np.clip(d * 40, 0, 255).astype(np.uint8)).save(f"png/{side}-{n}-diff.png")
            y, x = np.unravel_index(d.argmax(), d.shape); y0, x0 = max(0, min(H - 80, y - 40)), max(0, min(W - 120, x - 60))
            crop = np.concatenate([a[y0:y0+80, x0:x0+120, :3], b[y0:y0+80, x0:x0+120, :3]], axis=1)
            Image.fromarray(crop).resize((1200, 400), 0).save(f"png/{side}-{n}-worst.png")
            if side == "px-cards": Image.fromarray(b[..., :3]).save(f"png/{n}-full.png")
