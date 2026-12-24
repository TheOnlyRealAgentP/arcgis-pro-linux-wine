"""Cuts the connection, moves the map, saves, and times how long the tools stay greyed out and when the project file is written.
Usage: net-save.py FOLDER SECONDS_WITHOUT CONTROL HOW [nosave]     like net-loss.py"""
import glob, os, sys
H = os.path.dirname(os.path.abspath(__file__)); src = open(H + '/net-loss.py').read(); nosave = 'nosave' in sys.argv
exec(src[:src.index("\nM.click(main()[0] + 365")])
aprx = glob.glob(os.environ['WINEPREFIX'] + '/drive_c/users/*/Documents/ArcGIS/Projects/Demo/Demo.aprx')[0]; saved = lambda: os.stat(aprx).st_mtime_ns
def colour():
    """How colourful the ribbon is. Disabled tools lose their colour."""
    picture('now'); a = np.asarray(Image.open(f'{OUT}/now.png').convert('RGB')).astype(int)[main()[1] + 60:main()[1] + 160, 20:1500]
    return float(((a.max(2) - a.min(2)) > 60).mean())
def grey(): return colour() < base * .5
def watch(label, secs):
    t = time.time(); m = saved(); g = None; done = False
    while time.time() - t < secs:
        n = grey()
        if n != g: print(f'   {label}: {time.time() - t:5.1f}s tools', 'greyed out' if n else 'usable', flush=True); g = n
        if not done and saved() != m: print(f'   {label}: {time.time() - t:5.1f}s project file written', flush=True); done = True
        if (done or nosave) and not g and time.time() - t > 12: break
        time.sleep(.3)
M.click(main()[0] + 365, main()[1] + 186); time.sleep(5); base = colour(); print('colour at start', round(base, 4))
x, y = main()[0] + 850, main()[1] + 560; M.drag(x, y, x - 200, y - 100); time.sleep(2)
def tabs(): M.click(main()[0] + 560, main()[1] + 186); time.sleep(2); M.click(main()[0] + 365, main()[1] + 186)
tabs(); watch('online, tabs', 13)
net = lambda w: open(ctl, 'w').write(w); net(how); print('network', how, flush=True); time.sleep(.5)
try:
    M.drag(x, y, x - 300, y + 150)
    if nosave: tabs()
    else: time.sleep(.5); ag.combo(0x11, 0x53)
    watch('offline, ' + ('tabs' if nosave else 'save'), lost); picture('end')
finally: net('on'); print('network on', flush=True)
watch('back', 14); print('dialogs', dialogs(), 'answer', round(ag.answer(h), 1), 'ms')
