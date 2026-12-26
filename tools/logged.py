"""Every rule of issue 333, checked in the real browser against the requests it really makes."""
import json, os, subprocess, sys, time, traceback
from pathlib import Path
from browser import *
exe, out = sys.argv[1], Path(sys.argv[2]); LOG = Path(os.environ['REQLOG']); results = []
ON = '[search]\nsuggestions = true\n'

def rows(): return [json.loads(l) for l in LOG.read_text().splitlines()]
def asked(since): return [r for r in rows() if r['event'] == 'request' and r['suggest'] and r['t'] >= since]
def check(name, ok, detail): results.append({'check': name, 'ok': bool(ok), 'detail': detail}); print('PASS' if ok else 'FAIL', name, '|', detail, flush=True)

def bar(text, delay=50, wait=1.6, shot=None, b=None, close=True):
    """Types into a new address bar and says which suggestion requests that made."""
    key('ctrl+t'); time.sleep(.5); t = time.time(); typed(text, delay); time.sleep(wait); got = asked(t)
    if shot: b.shot(shot)
    if close: key('Escape', 'Escape'); time.sleep(.4)
    return got

def searched(text, since):
    """Presses Enter and says whether the search itself went out: proof that the typing had reached the bar."""
    key('Return'); time.sleep(3.5); return any(r['event'] == 'request' and not r['suggest'] and '/search' in r['path'] and r['q'] == text and r['t'] >= since for r in rows())

def said(got): return f'{len(got)} requests ' + str([r['q'] for r in got])

def part(name, config, run):
    b = None
    try: b = Browser(exe, out / name, config).launch(); run(b); check(f'{name}: browser still running', b.alive(), '')
    except Exception as e: traceback.print_exc(); check(f'{name}: finished', False, repr(e))
    finally:
        if b and getattr(b, 'app', None): b.quit()

def off(b):
    t = time.time(); got = bar('where to find', shot='log-off', b=b, close=False); check('Off by default: nothing is sent', not got, said(got)); check('Off: Enter still searches', searched('where to find', t), '')

def on(b):
    got = bar('where to find', 60, shot='log-on', b=b); check('Typed quickly, one request for the whole text', [r['q'] for r in got] == ['where to find'], said(got))
    ends = {r['id']: r for r in rows() if r['event'] != 'request'}
    done = [ends.get(r['id'], {}) for r in got]; check('Google answered', done and done[0].get('status') == 200 and 'where to find' in done[0].get('body', ''), str(done)[:260])
    heads = got[0]['headers'] if got else {}; check('The request has no cookie and no referrer', got and not {'cookie', 'referer', 'authorization'} & set(heads), str(heads))
    t = time.time(); got = bar('rust book', 420, 1.8); check('Typed slowly, at most one request per key', 1 <= len(got) <= 9 and got[-1]['q'] == 'rust book', said(got))
    for text in ('github.com', 'https://example.com/a', 'localhost:3000', '192.168.1.1', 'someone@example.com', '~/Documents/tax return.pdf'):
        got = bar(text, 25, 1.2); check(f'Not sent: {text}', not got, said(got))
    got = bar('bookmark ' * 14, 8, 1.2); check('Not sent: text over 100 characters', not got, said(got))
    before = x('search', '--onlyvisible', '--class', 'elaris').split(); key('ctrl+shift+n'); time.sleep(3); new = [w for w in x('search', '--onlyvisible', '--class', 'elaris').split() if w not in before]
    check('A private window opened', len(new) == 1, str(new))
    if new:
        b.place(new[-1]); time.sleep(1); t = time.time(); click(130, 50); time.sleep(.6); typed('where to find', 60); time.sleep(1.8); b.shot('log-private'); got = asked(t)
        check('Private window: nothing is sent', not got, said(got)); check('Private window: Enter still searches', searched('where to find', t), '')

def slow(b):
    Path('/tmp/suggest-delay').write_text('3')
    try:
        key('ctrl+t'); time.sleep(.5); t = time.time()
        for part_ in ('where', ' to', ' find'): typed(part_, 40); time.sleep(.5)
        b.shot('log-slow-waiting'); time.sleep(3.4); b.shot('log-slow-arrived'); got = asked(t); every = rows()
        check('Typing on replaces the request', [r['q'] for r in got] == ['where', 'where to', 'where to find'], said(got))
        gone = [r for r in every if r['event'] == 'response' and r['suggest'] and r['t'] >= t]; check('Only the last of them is answered; the earlier two were stopped', len(gone) == 1, f'{len(gone)} answered')
        key('Escape', 'Escape')
    finally: Path('/tmp/suggest-delay').unlink()

def offline(b):
    rule = ['-A', 'OUTPUT', '-p', 'tcp', '--dport', '8080', '-j', 'REJECT']; subprocess.run(['sudo', 'iptables', *rule], check=True)
    try: bar('where to find', shot='log-offline', b=b); check('No network: the bar still works', b.alive(), 'see log-offline.png')
    finally: subprocess.run(['sudo', 'iptables', '-D', *rule[1:]], check=True)

def engine(name, host):
    def run(b):
        got = bar('where to find', shot=f'log-engine-{name}', b=b, wait=2.5); ends = {r['id']: r for r in rows() if r['event'] != 'request'}
        answers = [ends.get(r['id'], {}) for r in got]; check(f'{name}: asked at {host}', [r['host'] for r in got] == [host], said(got) + ' ' + str([(a.get('status'), a.get('body', a.get('error', ''))[:120]) for a in answers]))
    return run

def given_back(b):
    """Text typed for the user's own engine must not reach Google when Escape gives it back to the bar."""
    key('ctrl+t'); time.sleep(.5); typed('k acme layoffs', 40); time.sleep(1); t = time.time(); key('Escape'); time.sleep(1.5); b.shot('log-given-back'); got = asked(t)
    check('Own engine, then Escape: the text is not sent to Google', not [r for r in got if 'acme' in (r['q'] or '')], said(got))
    t = time.time()
    for combo in ('ctrl+z', 'ctrl+z', 'ctrl+shift+z', 'ctrl+shift+z'): key(combo); time.sleep(.7); b.shot('log-undo-' + combo.replace('+', '-'))
    got = asked(t); check('Undo and redo after that send nothing', not got, said(got))
    typed('x', 40); time.sleep(1.5); got = asked(t); b.shot('log-undo-typed'); check('Redo went back to the own engine: typing on there sends nothing', not got, said(got))
    key('Escape'); time.sleep(1.2); got = asked(t); b.shot('log-undo-left'); check('Leaving it again sends nothing', not got, said(got))
    typed('y', 40); time.sleep(1.5); got = asked(t); b.shot('log-undo-typed-google'); check('Typing on in the Google bar asks again', len(got) == 1, said(got)); key('Escape', 'Escape')

def typo(b):
    key('ctrl+t'); time.sleep(.5); t = time.time(); typed('rust', 40); time.sleep(1.5); typed('s', 20); key('BackSpace', gap=.02); time.sleep(1.2); got = asked(t); key('Escape', 'Escape')
    check('A corrected typo does not ask again', [r['q'] for r in got] == ['rust'], said(got))

def custom(b): got = bar('where to find', shot='log-custom', b=b); check('Custom engine: nothing is sent', not got, said(got))

def private(b):
    before = x('search', '--onlyvisible', '--class', 'elaris').split(); key('ctrl+shift+n'); time.sleep(3); new = [w for w in x('search', '--onlyvisible', '--class', 'elaris').split() if w not in before]
    check('A private window opened', len(new) == 1, str(new)); b.place(new[-1]); time.sleep(1); t = time.time(); click(130, 50); time.sleep(.6); typed('where to find', 60); time.sleep(1.8); b.shot(f'log-{b.out.name}-typed'); got = asked(t)
    check('Private window: nothing is sent while typing', not got, said(got)); key('Return'); seen = None
    for i in range(24):
        time.sleep(1); seen = next((r for r in rows() if r['event'] == 'request' and not r['suggest'] and '/search' in r['path'] and r['q'] == 'where to find' and r['t'] >= t), None)
        if i == 4: b.shot(f'log-{b.out.name}-after-5s')
        if seen: break
    time.sleep(1); b.shot(f'log-{b.out.name}-end'); check('Private window: Enter searches', seen, f"after {seen['t'] - t:.1f} s" if seen else 'no search in 24 s')

def rate(config):
    """Five new browsers: does the first search of a private window load?"""
    def run(_):
        done = []
        for n in range(5):
            b = Browser(exe, out / f'{_.out.name}-try{n}', config).launch(); before = x('search', '--onlyvisible', '--class', 'elaris').split(); key('ctrl+shift+n'); time.sleep(2)
            new = [w for w in x('search', '--onlyvisible', '--class', 'elaris').split() if w not in before]; b.place(new[-1]); time.sleep(.6); t = time.time(); click(130, 50); time.sleep(.5); typed('where to find', 30); time.sleep(.6); key('Return'); hit = None
            for i in range(20):
                time.sleep(.5); hit = next((r['t'] - t for r in rows() if r['event'] == 'request' and '/search' in r['path'] and r['q'] == 'where to find' and r['t'] >= t), None)
                if hit: break
            done.append(round(hit, 1) if hit else None); b.shot(f'{_.out.name}-try{n}') if not hit else None; b.quit()
        check('First private search loads', None not in done, 'RATE ' + json.dumps(done))
    return run

KAGI = '\n[search.engines.kagi]\nname = "Kagi"\nurl = "https://kagi.com/search?q=%s"\nkeyword = "k"\n'
GROUPS = [('givenback', ON + KAGI, given_back), ('typo', ON, typo), *[(f'rate{i}', '', rate('')) for i in range(8)], *[(f'rateon{i}', '', rate(ON)) for i in range(4)], ('privateon', ON, private), ('privateoff', '', private), ('off', '', off), ('on', ON, on), ('slow', ON, slow), ('offline', ON, offline),
          ('bing', ON + 'engine = "bing"\n', engine('bing', 'www.bing.com')), ('duckduckgo', ON + 'engine = "duckduckgo"\n', engine('duckduckgo', 'duckduckgo.com')), ('brave', ON + 'engine = "brave"\n', engine('brave', 'search.brave.com')),
          ('custom', ON + 'engine = "kagi"\n' + KAGI, custom)]
only = sys.argv[3].split('-', 1)[1].split('+') if '-' in sys.argv[3] else [g[0] for g in GROUPS]
for g in GROUPS:
    if g[0] in only and g[0].startswith('rate'): g[2](type('Trial', (), {'out': out / g[0]}))  # starts its own browsers, one at a time
    elif g[0] in only: part(*g)
(out / 'results.json').write_text(json.dumps(results, indent=1)); bad = [r for r in results if not r['ok']]; print(f'{len(results) - len(bad)} of {len(results)} pass'); sys.exit(bool(bad))
