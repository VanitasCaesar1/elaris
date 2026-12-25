"""First look: pictures of the places the film needs, to find where things are."""
import sys, time
from pathlib import Path
from browser import *
exe, out = sys.argv[1], Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
b = Browser(exe, out / 'probe', '[search]\nsuggestions = true\n').launch(); b.shot('p0-start')
key('ctrl+t'); time.sleep(.6); typed('where to find', 60); time.sleep(2.5); b.shot('p1-typed')
key('Down', 'Down'); time.sleep(.4); b.shot('p2-down'); key('Escape', 'Escape'); time.sleep(.5)
key('ctrl+l'); time.sleep(.5); typed('elaris://settings/search', 10); time.sleep(.3); key('Return'); time.sleep(2); b.shot('p3-settings')
key('ctrl+shift+n'); time.sleep(3); b.shot('p4-private'); print(x('search', '--onlyvisible', '--class', 'elaris'))
b.quit()
