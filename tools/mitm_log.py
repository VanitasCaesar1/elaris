"""mitmproxy addon: one JSON line for every request the browser makes, with its times, and a delay on demand."""
import asyncio, json, os, time
OUT = os.environ['REQLOG']
SUGGEST = (('www.google.com', '/complete/search'), ('www.bing.com', '/osjson.aspx'), ('duckduckgo.com', '/ac/'), ('search.brave.com', '/api/suggest'))

def is_suggest(f): return any(f.request.pretty_host == h and f.request.path.startswith(p) for h, p in SUGGEST)
def write(**row):
    with open(OUT, 'a') as o: o.write(json.dumps(row) + '\n')

class Log:
    async def request(self, f):
        s = is_suggest(f)
        write(event='request', id=f.id, t=time.time(), suggest=s, host=f.request.pretty_host, path=f.request.path[:400], method=f.request.method,
              q=dict(f.request.query).get('q') or dict(f.request.query).get('query'), headers={k.lower(): v[:200] for k, v in f.request.headers.items()} if s else {'cookie': bool(f.request.headers.get('cookie'))})
        delay = '/tmp/suggest-delay'
        if s and os.path.exists(delay): await asyncio.sleep(float(open(delay).read()))
    def response(self, f): write(event='response', id=f.id, t=time.time(), suggest=is_suggest(f), status=f.response.status_code, bytes=len(f.response.raw_content or b''), set_cookie=bool(f.response.headers.get('set-cookie')), body=(f.response.get_text(strict=False) or '')[:600] if is_suggest(f) else '')
    def error(self, f): write(event='error', id=f.id, t=time.time(), suggest=is_suggest(f), error=str(f.error))
addons = [Log()]
