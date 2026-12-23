import collections, statistics as st
rows, order = collections.defaultdict(list), []
for line in open("out.txt"):
    side, name, *r = line.split()
    if (name, side) not in rows: order.append((name, side))
    # median and p95 of the frame in us, rebuilds a frame, layer passes, layer kB, us recording the drawing, us waiting for the GPU, picture
    rows[name, side].append([float(r[2]), float(r[3]), float(r[5]), int(r[6]), int(r[7]), float(r[8]), float(r[9]), r[10]])
first = {}
for name, side in order:
    v = rows[name, side]; col = lambda i: [x[i] for x in v]
    base = first.setdefault(name, v)
    med = st.median(col(0)); was = st.median(x[0] for x in base)
    print(f"SUM {name:22} {side:7} {med:7.0f} us ({min(col(0)):.0f}-{max(col(0)):.0f}) {100*med/was-100:+4.0f}%  p95 {st.median(col(1)):7.0f}  rebuilds {v[0][2]:.2f}  passes {v[0][3]:3} kB {v[0][4]:6}  draw {st.median(col(5)):6.0f}  gpu {st.median(col(6)):7.0f}  px {v[0][7]}{'' if v[0][7]==base[0][7] else ' (differs)'}")
