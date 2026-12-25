"""The film: a new profile, the setting turned on by hand, then suggestions from the real search engine."""
import sys, time
from pathlib import Path
from browser import *
exe, out = sys.argv[1], Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
b = Browser(exe, out / 'walk').launch()
try:
    b.film(); time.sleep(.6)
    b.say('Off by default: only the local row, as before'); key('ctrl+t'); time.sleep(.6); typed('where to find'); time.sleep(1.8); b.shot('1-off-by-default'); key('Escape', 'Escape')
    b.say('Settings > Search: turn on Search suggestions'); click(238, 776); time.sleep(1.4); click(334, 288); time.sleep(1.2); b.shot('2-setting-off'); click(1195, 273); time.sleep(1.2); b.shot('3-setting-on')
    b.say('Type: suggestions from Google appear under the local row'); key('ctrl+t'); time.sleep(.6); typed('where to find'); time.sleep(2.2); b.shot('4-suggestions')
    b.say('Typing on updates them; the first row stays what you typed'); typed(' a notary'); time.sleep(2.2); b.shot('5-typing-on')
    b.say('Down, Down: pick one, then Enter searches for it'); key('Down', 'Down', gap=.5); time.sleep(.8); b.shot('6-picked'); key('Return'); time.sleep(5); b.shot('7-searched-picked')
    b.say('Without picking one, Enter searches exactly what you typed'); key('ctrl+t'); time.sleep(.6); typed('rust book'); time.sleep(1.8); b.shot('8-before-enter'); key('Return'); time.sleep(5); b.shot('9-searched-typed')
    b.say('@ddg asks DuckDuckGo instead, for this search only'); key('ctrl+t'); time.sleep(.6); typed('@ddg rust'); time.sleep(2.4); b.shot('10-duckduckgo'); key('Escape', 'Escape', 'Escape')
    b.say('A web address: nothing is sent, no suggestions'); key('ctrl+t'); time.sleep(.6); typed('github.com', 50); time.sleep(1.8); b.shot('11-address'); key('Escape', 'Escape')
    b.say('A private window: nothing is sent, no suggestions'); before = x('search', '--onlyvisible', '--class', 'elaris').split(); key('ctrl+shift+n'); time.sleep(2.2)
    new = [w for w in x('search', '--onlyvisible', '--class', 'elaris').split() if w not in before]; b.place(new[-1]); time.sleep(1); click(130, 50); time.sleep(.8); typed('where to find'); time.sleep(2); b.shot('12-private'); time.sleep(.8)
    assert b.alive(); b.cut('search-suggestions')
finally: b.quit()
