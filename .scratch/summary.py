import collections, statistics as st
rows = collections.defaultdict(list)
for line in open("out.txt"):
    side, name, *r = line.split()
    rows[name, side].append([float(x) for x in r[2:4]] + [float(r[5]), int(r[6]), int(r[7]), r[8]])
for name in sorted({n for n, _ in rows}):
    base = st.median(x[0] for x in rows[name, "main"])
    for side in ("main", "ours"):
        v = rows[name, side]
        if not v: continue
        med, p95 = [x[0] for x in v], [x[1] for x in v]
        print(f"SUM {name:20} {side:5} median {st.median(med):7.0f} us ({min(med):.0f}-{max(med):.0f}) {100*st.median(med)/base-100:+5.0f}%  p95 {st.median(p95):7.0f} ({min(p95):.0f}-{max(p95):.0f})  rebuilds {v[0][2]:.2f} passes {v[0][3]} kB {v[0][4]} px {v[0][5]}")
