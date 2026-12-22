"""Open the installed Elaris on a page that plays each format, and print what happened."""
import http.server, json, os, pathlib, re, signal, subprocess, sys, tempfile, threading, time

here = pathlib.Path(__file__).parent
report = threading.Event(); rows = []

class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def do_POST(self):
        rows.extend(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
        self.send_response(204); self.end_headers(); report.set()
    def do_GET(self):
        path = here / (self.path.lstrip("/") or "page.html")
        if not path.is_file():
            self.send_response(404); self.send_header("Content-Length", "0"); self.end_headers(); return
        data = path.read_bytes(); status, extra = 200, {}
        if m := re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range", "")):
            a = int(m[1]); b = min(int(m[2] or len(data) - 1), len(data) - 1)
            extra["Content-Range"] = f"bytes {a}-{b}/{len(data)}"; data = data[a:b + 1]; status = 206
        kind = {".html": "text/html", ".mp4": "video/mp4", ".webm": "video/webm", ".m4a": "audio/mp4", ".mp3": "audio/mpeg"}[path.suffix]
        self.send_response(status)
        for k, v in {"Content-Type": kind, "Content-Length": str(len(data)), "Accept-Ranges": "bytes", **extra}.items(): self.send_header(k, v)
        self.end_headers(); self.wfile.write(data)

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
home = tempfile.mkdtemp()
env = dict(os.environ, HOME=home, XDG_RUNTIME_DIR=home, ELARIS_DATA_DIR=home + "/data", LIBGL_ALWAYS_SOFTWARE="1")
log = open(home + "/log", "w")
app = subprocess.Popen([sys.argv[1], f"http://127.0.0.1:{server.server_port}/"], env=env, stdout=log, stderr=log, start_new_session=True)
finished = report.wait(100)
loaded = set()
for proc in pathlib.Path("/proc").glob("[0-9]*"):
    try:
        name = os.readlink(proc / "exe").rsplit("/", 1)[-1]
        for line in (proc / "maps").read_text().splitlines():
            if "libavcodec" in line: loaded.add((name, line.split()[-1]))
    except OSError: pass
state = app.poll()
try: os.killpg(app.pid, signal.SIGTERM)
except OSError: pass
time.sleep(1)
print("RESULT", os.environ.get("CASE"), "finished" if finished else f"no report (app exit {state})")
for r in rows: print("RESULT  ", json.dumps(r))
for item in sorted(loaded): print("RESULT   loaded:", *item)
text = pathlib.Path(home + "/log").read_text(errors="replace")
print("--- log\n" + "\n".join(l for l in text.splitlines() if finished is False or re.search("ffmpeg|avcodec|media|decod", l, re.I))[-5000:])
