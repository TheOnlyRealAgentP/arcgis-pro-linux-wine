"""Puts ArcGIS on a second monitor and unplugs it, again and again, and watches whether ArcGIS survives.
Usage: replug.py SECONDS     inside a hidden GNOME desktop (shell.sh) with a project open"""
import os, sys
src = open(os.path.dirname(os.path.abspath(__file__)) + '/two-screens.py').read(); secs = float(sys.argv[1]); sys.argv = [sys.argv[0], '0', '/tmp']
exec(src[:src.index('def windows')].replace('time.sleep(1.5); M.home()', 'time.sleep(.3)').replace('time.sleep(2.5); M.home()', 'time.sleep(.5)'))
sys.path.insert(0, HERE); from stale import Agent, main_window
def pids(exe): return subprocess.run(['pgrep', '-f', exe], capture_output=True, text=True).stdout.split()
def ours(exe):
    r = []
    for p in pids(exe):
        try: e = open(f'/proc/{p}/environ', 'rb').read()
        except OSError: continue
        if ('WINEPREFIX=' + os.environ['WINEPREFIX'] + '\0').encode() in e + b'\0' and exe.lower() in open(f'/proc/{p}/cmdline').read().lower(): r.append(p)
    return r
ag = Agent(); h = main_window(ag)['h']; desk = ours('explorer.exe'); t0 = time.time(); n = there = 0
while time.time() - t0 < secs and ours('ArcGISPro.exe'):
    s = Screen(); ag.show(h, 9); ag.pos(h, 2000, 40, 1400, 900); time.sleep(.15); ag.show(h, 3); time.sleep(.35)
    m = main_window(ag); there += bool(m and m['r'][0] >= 1900); s.unplug(); n += 1
time.sleep(1); print(f'{n} unplugs ({there} with ArcGIS on that screen) in {time.time() - t0:.0f} s:', 'ArcGIS is still running' if ours('ArcGISPro.exe') else 'ArcGIS QUIT', '| explorer.exe', desk, '->', ours('explorer.exe'), flush=True)
