"""turns.py ROUNDS "SIDE ..." [SCREEN ...]: runs the sides' `screen_costs` in turn, the whole of it or one screen at a time, and prints
each side's medians (FINAL side kind name cells...) and how the other sides compare with the first (VS side name frame p95 mean)."""
import collections, os, re, statistics as st, subprocess, sys
rounds, sides, screens = int(sys.argv[1]), sys.argv[2].split(), sys.argv[3:]
rows, order = collections.defaultdict(list), []
def go(side, only):
    env = dict(os.environ, ELARIS_SCREEN_FRAMES=os.environ.get('FRAMES', '120'), **({'ELARIS_SCREEN_COSTS': only} if only else {}))
    p = subprocess.run([f'bin/{side}', 'screen_costs', '--ignored', '--nocapture'], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors='replace')
    kind = ''
    for line in p.stdout.split('\n'):
        name, *cells = line.split() or ['']
        if name in ('screen', 'action'): kind = name; continue
        if not re.fullmatch(r'(tabs|asleep|omnibox|settings|bookmarks|downloads|pages)-[a-z0-9-]+', name): continue
        if (kind, name) not in order: order.append((kind, name))
        rows[side, name].append(cells)
    if p.returncode: print('BROKEN', side, only, p.stdout[-1500:], flush=True)
for r in range(rounds):
    # Who goes first changes every round, so a machine that warms up or slows down hits both alike.
    turn = sides[r % len(sides):] + sides[:r % len(sides)]
    for only in screens or [None]:
        for side in turn: go(side, only)
    print('ROUND', r + 1, flush=True)
num = lambda c: None if c == '-' else float(c)
def med(side, name, i):
    v = [num(r[i]) for r in rows[side, name]]
    return None if not v or None in v else st.median(v)
for side in sides:
    for kind, name in order:
        out = []
        for i in range(len(rows[side, name][0])):
            cells = [r[i] for r in rows[side, name]]
            try: n = [float(c) for c in cells]; out.append(f'{st.median(n):g}' + (f'({min(n):g}-{max(n):g})' if min(n) != max(n) else ''))
            except ValueError: out.append(cells[0] if len(set(cells)) == 1 else 'DIFFERS')
        print('FINAL', side, kind, name, *out)
for kind, name in order:
    # Cells: a screen's are kinstr p95 render us mean p95 max rebuilds us-then passes kB pixels; an action's kinstr render first worst max mean frames passes kB.
    time, high, mean, passes = (3, 5, 4, 9) if kind == 'screen' else (2, 3, 5, 7)
    base = rows[sides[0], name]
    for side in sides[1:]:
        v = rows[side, name]; said = []
        for what, i in (('frame', time), ('p95' if kind == 'screen' else 'worst', high), ('mean', mean)):
            a, b = med(sides[0], name, i), med(side, name, i)
            each = [float(y[i]) / float(x[i]) - 1 for x, y in zip(base, v)]
            sure = all(e < -0.02 for e in each) or all(e > 0.02 for e in each)
            said.append(f'{what} {a:.0f} -> {b:.0f} us {100 * b / a - 100:+.0f}%{"" if sure else " ~"}')
        px = ''
        if kind == 'screen': px = '  same picture' if {r[-1] for r in v} == {r[-1] for r in base} else '  other picture'
        print(f'VS {side} {name}: ' + ', '.join(said) + f', passes {base[0][passes]} -> {v[0][passes]}, kB {base[0][passes + 1]} -> {v[0][passes + 1]}' + px)
