"""Snaps the window to half the screen (Super+Right, Super+Left) and gets it out again every way a person would.
Usage: snap.py FOLDER     inside a hidden GNOME desktop (shell.sh); TITLES names the window, ON2=1 does it on a second screen"""
import os, sys
src = open(os.path.dirname(os.path.abspath(__file__)) + '/two-screens.py').read(); sys.argv = [sys.argv[0], '0', sys.argv[1]]
exec(src[:src.index('bad = 0')]); say0 = say
def say(ok, what, *more): return say0(ok, what, *more, '| focus', focus())
SUPER, LEFTK, RIGHTK, UP, DOWN = 125, 105, 106, 103, 108
def combo(k):
    M.do('NotifyKeyboardKeycode', '(ub)', SUPER, True); time.sleep(.05); M.key(k); time.sleep(.05); M.do('NotifyKeyboardKeycode', '(ub)', SUPER, False); time.sleep(1.2)
def bar(): g = main(); return g[0] + int(g[2] * float(os.environ.get('BAR', '.395'))), g[1] + int(os.environ.get('BARY', '17'))
def dbl(): x, y = bar(); ok = M.aim(x, y); M.click(x, y); time.sleep(.08); M.click(x, y); time.sleep(1.2); return ok
def focus(): return subprocess.run(['xprop', '-root', '_NET_ACTIVE_WINDOW'], capture_output=True, text=True).stdout.split('#')[-1].strip()
half = lambda g: 940 <= g[2] <= 1010; full = lambda g: g[2] > 1900; free = lambda g: not half(g) and not full(g)
if os.environ.get('ON2'):
    Screen(); M.do('NotifyKeyboardKeycode', '(ub)', 42, True); combo(RIGHTK); M.do('NotifyKeyboardKeycode', '(ub)', 42, False); time.sleep(1)      # Super+Shift+Right
left = 1920 if os.environ.get('ON2') else 0
g = main(); print('start', g)
if full(g): dbl(); say(free(main()), 'double click restores', main())
combo(RIGHTK); say(half(main()) and main()[0] > left + 900, 'Super+Right snaps', main())
dbl(); say(full(main()), 'double click on a snapped window maximises', main())
combo(DOWN); print('      Super+Down', main(), focus())
combo(LEFTK); say(half(main()), 'Super+Left snaps', main())
combo(UP); say(full(main()), 'Super+Up maximises', main())
combo(LEFTK); x, y = bar(); M.drag(x, y, x + 400, y + 200, n=30); time.sleep(1); g = main(); say(free(g), 'dragging the title bar pulls it out', g)
combo(RIGHTK); g = main(); print('      snapped', g); combo(LEFTK); g = main(); say(g[0] - left < 21 and half(g), 'Super+Left moves it to the other side', g)
print('light', picture('snap'))
