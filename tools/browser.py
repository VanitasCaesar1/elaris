"""Starts the real browser under X11 on a new profile, gives it real key presses and clicks (xdotool), films it (ffmpeg)."""
import json, os, signal, subprocess, threading, time
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFont
W, H, FPS, FOOT = 1280, 800, 30, 60

def x(*a): return subprocess.run(['xdotool', *map(str, a)], capture_output=True, text=True, timeout=60).stdout.strip()

def screen():
    raw = subprocess.run(['xwd', '-root', '-silent'], capture_output=True, check=True, timeout=30).stdout
    head = np.frombuffer(raw[:100], '>u4'); size, w, h, line, colours = head[0], head[4], head[5], head[12], head[19]
    px = np.frombuffer(raw, 'u1', offset=int(size + colours * 12))[:int(line * h)].reshape(h, line)
    n = int(head[11]) // 8; return px[:, :w * n].reshape(h, w, n)[:, :, 2::-1].copy()

def key(*names, gap=.12):
    for n in names: x('key', '--clearmodifiers', n); time.sleep(gap)
def typed(text, delay=90): x('type', '--delay', delay, text)
def click(px, py): x('mousemove', px, py); time.sleep(.25); x('click', 1)

PAGE = '''<!doctype html><meta charset=utf-8><title>Reading list</title><style>body{margin:64px auto;max-width:640px;font:17px/1.6 "DejaVu Sans",sans-serif;color:#223}h1{font-size:30px}</style>
<h1>Reading list</h1><p>A page on this machine, so the address bar has something open behind it.</p>'''

class Browser:
    def __init__(self, exe, out, config=''):
        self.exe, self.out, self.marks, self.ff = str(exe), Path(out), [], None
        data = self.out / 'data'; data.mkdir(parents=True); (self.out / 'home').mkdir()
        (data / 'setup.started').touch(); (self.out / 'page.html').write_text(PAGE)
        if config: (data / 'config.toml').write_text(config)
        tabs = [{'url': (self.out / 'page.html').resolve().as_uri(), 'title': 'Reading list', 'favicon': None}]
        (data / 'session.json').write_text(json.dumps({'format': 1, 'restore_on_launch': True, 'windows': [{'version': 5, 'active_tab': 0, 'favourites': [], 'tabs': tabs}]}))

    def launch(self):
        env = os.environ | {'ELARIS_DATA_DIR': str((self.out / 'data').resolve()), 'HOME': str((self.out / 'home').resolve()), 'LIBGL_ALWAYS_SOFTWARE': '1', 'RUST_BACKTRACE': '1', 'ELARIS_LOG': 'info,engine=debug'}
        x('mousemove', 900, 760); self.log = open(self.out / 'app.log', 'w')
        self.app = subprocess.Popen([self.exe], env=env, stdout=self.log, stderr=self.log, start_new_session=True)
        until, w = time.monotonic() + 60, None
        while not w:
            assert self.app.poll() is None and time.monotonic() < until, 'no window: ' + (self.out / 'app.log').read_text()[-1500:]
            time.sleep(.3); w = (x('search', '--onlyvisible', '--pid', self.app.pid).split() or x('search', '--onlyvisible', '--class', 'elaris').split() or [None])[-1]
        self.window = w; self.place(w); self.rest(1.5, 15); return self

    def place(self, w): x('windowmove', w, 0, 0); x('windowsize', w, W, H); time.sleep(.5); x('windowactivate', w)
    def alive(self): return self.app.poll() is None

    def rest(self, quiet=.7, limit=8):
        last, since, end = None, time.monotonic(), time.monotonic() + limit
        while time.monotonic() < end:
            now = screen().tobytes()
            if now != last: last, since = now, time.monotonic()
            if time.monotonic() - since > quiet: return
            time.sleep(.12)

    def shot(self, name): Image.fromarray(screen()).crop((0, 0, W, H)).save(self.out.parent / f'{name}.png'); print('SHOT', name, 'alive', self.alive(), flush=True)

    def film(self):
        self.ff = subprocess.Popen(['ffmpeg', '-y', '-loglevel', 'error', '-progress', 'pipe:1', '-f', 'x11grab', '-draw_mouse', '1', '-framerate', str(FPS), '-video_size', f'{W}x{H}', '-i', os.environ['DISPLAY'],
                                    '-c:v', 'libx264', '-preset', 'ultrafast', '-qp', '0', str(self.out / 'raw.mkv')], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        for line in self.ff.stdout:
            if line.startswith('frame=') and int(line[6:]) > 0: self.t0 = time.monotonic() - int(line[6:]) / FPS; break
        threading.Thread(target=lambda: [None for _ in self.ff.stdout], daemon=True).start()

    def say(self, caption): self.marks.append((round(time.monotonic() - self.t0, 2), caption)); time.sleep(.5)

    def cut(self, name):
        """Ends the film and puts what is being done under it."""
        end = time.monotonic() - self.t0; self.ff.stdin.write('q'); self.ff.stdin.close(); self.ff.wait(timeout=30)
        font = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 24); args, chain = [], [f'[0:v]pad={W}:{H + FOOT}:0:0:0x14171c[c0]']
        for i, (t, caption) in enumerate(self.marks):
            im = Image.new('RGB', (W, FOOT), (20, 23, 28)); ImageDraw.Draw(im).text((20, 15), caption, font=font, fill=(240, 242, 245)); im.save(self.out / f'cap{i}.png'); args += ['-i', str(self.out / f'cap{i}.png')]
            till = self.marks[i + 1][0] if i + 1 < len(self.marks) else end + 1
            chain.append(f"[c{i}][{i + 1}:v]overlay=0:{H}:enable='between(t,{t},{till})'[c{i + 1}]")
        subprocess.run(['ffmpeg', '-y', '-loglevel', 'error', '-i', str(self.out / 'raw.mkv'), *args, '-filter_complex', ';'.join(chain), '-map', f'[c{len(self.marks)}]', '-c:v', 'libx264', '-preset', 'medium', '-crf', '20', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', str(self.out.parent / f'{name}.mp4')], check=True)
        print('FILM', name, f'{end:.0f} s', flush=True)

    def quit(self):
        self.app.send_signal(signal.SIGTERM)
        try: self.app.wait(timeout=8)
        except subprocess.TimeoutExpired: os.killpg(self.app.pid, signal.SIGKILL); self.app.wait()
        text = (self.out / 'app.log').read_text(errors='replace'); print('LOG', self.out.name, 'panics', text.count('panicked at'), 'lines', len(text.splitlines()), flush=True)
