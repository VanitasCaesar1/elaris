"""A PDF opened from Downloads: press the viewer's Save, and see what the browser shows and what is on disk."""
import json, shutil, sys, time
from pathlib import Path
sys.path.insert(0, 'tools')
from browser import *
exe, out, part = sys.argv[1], Path(sys.argv[2]), sys.argv[3]
layout = part.split('-')[-1]
config = {'horizontal': '[appearance]\ntab_layout = "horizontal"\n'}.get(layout, '')
SAVE = (1222, {'horizontal': 92, 'collapsed': 54}.get(layout, 30))
b = Browser(exe, out / part, config)
dl = b.out / 'home' / 'Downloads'; dl.mkdir()
pdf = dl / 'Linux for pentesters.pdf'; shutil.copy('m1.pdf', pdf)
tabs = [{'url': pdf.resolve().as_uri(), 'title': 'PDF', 'favicon': None}]
(b.out / 'data' / 'session.json').write_text(json.dumps({'format': 1, 'restore_on_launch': True, 'windows': [{'version': 5, 'active_tab': 0, 'favourites': [], 'tabs': tabs}]}))
b.launch(); time.sleep(6); b.shot(f'{part}-0-open')
b.film(); b.say('A PDF from Downloads is open'); time.sleep(1)
b.say('Click Save in the viewer')
if layout == 'collapsed': key('ctrl+s'); time.sleep(1); b.shot(f'{part}-0-collapsed')
x('mousemove', *SAVE); time.sleep(1.2); b.shot(f'{part}-1-hover'); x('click', 1)
for i in range(8): time.sleep(.25); b.shot(f'{part}-2-after{i}')
b.say('Afterwards'); time.sleep(2); b.shot(f'{part}-3-later'); b.cut(part)
print('FILES', [(p.name, p.stat().st_size) for p in sorted(dl.iterdir())], flush=True)
b.quit()
