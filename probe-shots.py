import sys, os, base64, io
import numpy as np
from PIL import Image
base, again, new, scale = sys.argv[1:5]
def load(p): return np.asarray(Image.open(p).convert("RGBA")).astype(int)
names = sorted(n for n in os.listdir(base) if n.endswith(".png") and not n.endswith(".diff.png"))
flaky, changed = set(), []
for n in names:
    a = load(f"{base}/{n}")
    for d in (again,):
        p = f"{d}/{n}"
        if os.path.exists(p):
            b = load(p)
            if a.shape != b.shape or np.abs(a - b).max() > 1: flaky.add(n)
    p = f"{new}/{n}"
    if not os.path.exists(p): print("PROBE shots missing", n); continue
    b = load(p)
    if a.shape != b.shape: print("PROBE shots size", n, a.shape, b.shape); continue
    d = np.abs(a - b).max(axis=2)
    if d.max() == 0: continue
    ys, xs = np.nonzero(d > 1)
    changed.append((int(d.max()), n, int((d > 0).sum()), len(ys), (int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1) if len(ys) else None))
print(f"PROBE shots {scale}x: {len(names)} captures, {len(flaky)} differ between two runs of main, {len(changed)} differ from main at all, {sum(1 for c in changed if c[3])} by more than 1 level")
print("PROBE shots flaky:", " ".join(sorted(flaky))[:1500])
changed.sort(reverse=True)
for most, n, any_, over, box in changed[:80]:
    print(f"PROBE shots {'(flaky) ' if n in flaky else ''}{n}: up to {most}, {any_} pixels differ, {over} by over 1, box {box}")
# The clearest changes, before over after, four times as large.
crops = []
for most, n, any_, over, box in changed:
    if n in flaky or not box or len(crops) >= 14: continue
    a, b = Image.open(f"{base}/{n}").convert("RGB"), Image.open(f"{new}/{n}").convert("RGB")
    d = np.abs(load(f"{base}/{n}") - load(f"{new}/{n}")).max(axis=2)
    y, x = np.unravel_index(d.argmax(), d.shape)
    r = (max(0, x - 60), max(0, y - 16), min(a.width, x + 60), min(a.height, y + 16))
    w, h = (r[2] - r[0]) * 4, (r[3] - r[1]) * 4
    s = Image.new("RGB", (w * 2 + 8, h), (255, 0, 0))
    s.paste(a.crop(r).resize((w, h), Image.NEAREST), (0, 0)); s.paste(b.crop(r).resize((w, h), Image.NEAREST), (w + 8, 0))
    crops.append((n, r, s))
if crops:
    sheet = Image.new("RGB", (max(c[2].width for c in crops), sum(c[2].height + 6 for c in crops)), (0, 160, 0))
    y = 0
    for n, r, s in crops:
        print("PROBE shots crop", y, n, tuple(int(v) for v in r)); sheet.paste(s, (0, y)); y += s.height + 6
    out = io.BytesIO(); sheet.save(out, "PNG", optimize=True)
    data = base64.b64encode(out.getvalue()).decode()
    print("PROBE sheet bytes", len(data))
    for k in range(0, len(data), 4000): print("SHEET " + data[k:k + 4000])
