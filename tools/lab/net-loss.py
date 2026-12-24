"""Cuts the connection while working in ArcGIS, keeps working, and restores it.
Needs ArcGIS started through own-net.py; CONTROL is its control file, HOW is cut (packets vanish) or off (cable out).
Usage: net-loss.py FOLDER SECONDS_WITHOUT CONTROL HOW     inside a hidden GNOME desktop (shell.sh)"""
import os, sys
H = os.path.dirname(os.path.abspath(__file__)); src = open(H + '/two-screens.py').read(); lost = float(sys.argv[2]); ctl, how = sys.argv[3:5]; sys.argv = [sys.argv[0], '0', sys.argv[1]]
exec(src[:src.index('bad = 0')])
from stale import Agent, main_window
ag = Agent(); h = main_window(ag)['h']
t0 = time.time(); worst = {}
def step(phase, what, f, wait=1.0):
    f(); t = time.time(); ms = 0
    while time.time() - t < wait: ms = max(ms, ag.answer(h)); time.sleep(.1)
    worst[phase] = max(worst.get(phase, 0), ms); print(f'{time.time() - t0:5.1f}s {phase:8} {what:28} slowest answer {ms:7.1f} ms', flush=True)
def dialogs(): return [w['t'] for w in ag.tops() if w['t'] and w['h'] != h and 'Hidden' not in w['t'] and 'Shadow' not in w['t']]
def work(phase, secs):
    e = time.time() + secs; i = 0
    while time.time() < e:
        x, y = main()[0] + 850, main()[1] + 560
        step(phase, 'pan', lambda: M.drag(x, y, x - 300, y - 120 * (-1) ** i), 1)
        step(phase, 'zoom', lambda: [M.wheel(-1 if i % 2 else 1) or time.sleep(.05) for _ in range(3)], 1.5)
        if i % 3 == 1: step(phase, 'layout tab', lambda: M.click(main()[0] + 560, main()[1] + 186), 2); step(phase, 'map tab', lambda: M.click(main()[0] + 365, main()[1] + 186), 1.5)
        if i == 2: step(phase, 'save (Ctrl+S)', lambda: ag.combo(0x11, 0x53), 3)
        i += 1
M.click(main()[0] + 365, main()[1] + 186); time.sleep(4); work('online', 5); picture('net-1-online')
net = lambda w: open(ctl, 'w').write(w); net(how)
try: work('offline', lost); picture('net-2-offline'); print('dialogs offline', dialogs())
finally: net('on')
work('back', 6); time.sleep(5); picture('net-3-back'); print('dialogs after', dialogs()); print('slowest answers', {k: round(v) for k, v in worst.items()})
