import collections, statistics as st
rows = collections.defaultdict(list)
for line in open("out.txt"):
    side, *r = line.split()
    if len(r) > 8 and r[0].split("-")[0] in ("tabs", "settings", "bookmarks", "omnibox"): rows[r[0], side].append((int(r[3]), int(r[4]), r[7], r[8]))
for name in sorted({n for n, _ in rows}):
    base = st.median(x[0] for x in rows[name, "main"])
    for side in ("main", "rounded", "cards", "hover"):
        v = rows[name, side]; med = [x[0] for x in v]; p95 = [x[1] for x in v]
        print(f"{name:26}{side:9} median {st.median(med):7.0f} us ({min(med)}-{max(med)}) {100*st.median(med)/base-100:+5.0f}%  p95 {st.median(p95):7.0f} ({min(p95)}-{max(p95)})  passes {v[0][2]} kB {v[0][3]}")
