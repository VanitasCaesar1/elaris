"""each.py EXE NAMES: how long each test takes on its own, wall and processor seconds, slowest first."""
import os, subprocess, sys, threading, time, queue
exe, names = sys.argv[1], [n for n in open(sys.argv[2]).read().split('\n') if n]
todo, done = queue.Queue(), []
for n in names: todo.put(n)
def work():
    while True:
        try: n = todo.get_nowait()
        except queue.Empty: return
        t = time.perf_counter()
        p = subprocess.Popen([exe, '--exact', n, '--test-threads=1'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, cwd=os.environ.get('AT'))
        _, code, use = os.wait4(p.pid, 0); p.returncode = code
        done.append((use.ru_utime + use.ru_stime, time.perf_counter() - t, code, n))
ts = [threading.Thread(target=work) for _ in range(3)]
[t.start() for t in ts]; [t.join() for t in ts]
done.sort(reverse=True)
print(f'EACH total cpu {sum(d[0] for d in done):.0f} s over {len(done)} tests')
for cpu, wall, code, n in done[:60]: print(f'EACH {cpu:7.2f} {wall:7.2f} {"" if code == 0 else "FAILED "}{n}')
