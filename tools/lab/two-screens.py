"""Works on a second screen, unplugs it, and checks that ArcGIS comes back to the first one, still usable.
Usage: two-screens.py ROUNDS FOLDER     inside a hidden GNOME desktop (shell.sh) with one 1920x1080 monitor and a project open; SECOND=2560x1440 changes the other"""
import os, subprocess, sys, time
from gi.repository import Gio, GLib
import numpy as np
from PIL import Image
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mouse as M
bus = Gio.bus_get_sync(Gio.BusType.SESSION); S = 'org.gnome.Mutter.ScreenCast'; HERE = os.path.dirname(os.path.abspath(__file__)); OUT = sys.argv[2]; W, HT = map(int, os.environ.get('SECOND', '1920x1080').split('x'))
call = lambda p, i, n, a=None: bus.call_sync(S, p, i, n, a, None, 0, 5000).unpack()
class Screen:
    """An extra monitor, there until unplug()."""
    def __init__(s):
        s.s = call('/org/gnome/Mutter/ScreenCast', S, 'CreateSession', GLib.Variant('(a{sv})', ({},)))[0]
        st = call(s.s, S + '.Session', 'RecordVirtual', GLib.Variant('(a{sv})', ({'is-platform': GLib.Variant('b', True)},)))[0]
        loop = GLib.MainLoop(); node = []
        h = bus.signal_subscribe(S, S + '.Stream', 'PipeWireStreamAdded', st, None, 0, lambda *a: (node.append(a[5].unpack()[0]), loop.quit()))
        call(s.s, S + '.Session', 'Start'); t = GLib.timeout_add(4000, loop.quit); loop.run(); bus.signal_unsubscribe(h)
        s.p = subprocess.Popen(['gst-launch-1.0', '-q', 'pipewiresrc', f'path={node[0]}', '!', f'video/x-raw,width={W},height={HT},max-framerate=60/1', '!', 'fakesink'], stderr=subprocess.DEVNULL); time.sleep(1.5); M.home()
    def unplug(s): s.p.terminate(); call(s.s, S + '.Session', 'Stop'); time.sleep(2.5); M.home()          # the desktop moves the pointer
def windows():
    o = subprocess.run(['python3', HERE + '/list-windows.py'], capture_output=True, text=True).stdout
    return [([int(v) for v in l.split()[1:5]], l.split(' ', 5)[5][2:-1]) for l in o.splitlines() if 'guard' not in l]
def main(): return next(g for g, t in windows() if t in os.environ.get('TITLES', 'Demo').split('|'))
def picture(name, mon=0):
    """The picture of one monitor, and how much of it is light (ArcGIS is, the wallpaper isn't)."""
    src = open(HERE + '/screen.py').read().replace('mon[0][0][0]', f'mon[{mon}][0][0]'); f = f'{OUT}/{name}.png'
    subprocess.run(['python3', '-c', src, f], capture_output=True); return round(float((np.asarray(Image.open(f).convert('L')) > 200).mean()), 2)
def title(): g = main(); return g[0] + int(g[2] * .395), g[1] + 17
def dbl(): x, y = title(); M.click(x, y); time.sleep(.08); M.click(x, y); time.sleep(1.2)
def say(ok, what, *more): print('ok  ' if ok else 'BAD ', what, *more, flush=True); return ok
bad = 0
for n in range(int(sys.argv[1])):
    s = Screen(); g = main()
    if g[2] > 1900: dbl()
    x, y = title(); M.drag(x, y, x + 1920, y + 150, n=30); time.sleep(1); g = main(); bad += not say(g[0] >= 1900, 'dragged to the second screen', g)
    dbl(); g = main(); l = picture(f'{n}-second', 1); bad += not say(g[0] == 1920 and g[2] == W and l > .3, 'maximised there and drawn', g, l)
    s.unplug(); g = main(); l = picture(f'{n}-unplugged'); bad += not say(g[0] < 1900 and l > .3, 'unplugged: back on the first screen and drawn', g, l)
    a = picture(f'{n}-tab-a'); M.click(g[0] + 208, g[1] + 49); time.sleep(1.5); b = picture(f'{n}-tab-b')
    d = np.abs(np.asarray(Image.open(f'{OUT}/{n}-tab-a.png').convert('L')).astype(int) - np.asarray(Image.open(f'{OUT}/{n}-tab-b.png').convert('L')).astype(int))[80:200] > 24
    bad += not say(d.sum() > 2000, 'ribbon follows a click', int(d.sum())); M.click(g[0] + 150, g[1] + 49); time.sleep(1)
print(bad, 'problems')
