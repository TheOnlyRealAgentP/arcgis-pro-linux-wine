"""A real mouse and keyboard for a hidden GNOME desktop: events go through the desktop and Xwayland like a user's.
Needs the hidden desktop's DBUS_SESSION_BUS_ADDRESS. Use: from mouse import *; move(x,y); drag(x1,y1,x2,y2); click(x,y); wheel(n); key(evdev)"""
import ctypes as C, time
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION); N = 'org.gnome.Mutter.RemoteDesktop'
def call(path, iface, name, args=None): return bus.call_sync(N, path, iface, name, args, None, 0, 5000).unpack()
if not bus.get_unique_name() or call('/org/gnome/Mutter/RemoteDesktop', 'org.freedesktop.DBus.Properties', 'Get', GLib.Variant('(ss)', (N, 'Version')))[0] < 1: raise SystemExit('no remote desktop')
session = call('/org/gnome/Mutter/RemoteDesktop', N, 'CreateSession')[0]
def do(name, sig='()', *a): call(session, N + '.Session', name, GLib.Variant(sig, a) if a else None)
do('Start'); X = C.CDLL('libX11.so.6'); X.XOpenDisplay.restype = C.c_void_p; X.XDefaultRootWindow.restype = C.c_ulong; D = C.c_void_p(X.XOpenDisplay(None))
LEFT, RIGHT, MIDDLE = 272, 273, 274; at = [0, 0]
def rel(dx, dy): do('NotifyPointerMotionRelative', '(dd)', dx, dy); at[0] += dx; at[1] += dy
def home(): do('NotifyPointerMotionRelative', '(dd)', -20000.0, -20000.0); at[:] = [0, 0]; time.sleep(.05)
def move(x, y): rel(float(x - at[0]), float(y - at[1])); time.sleep(.03)
def where():
    """The pointer's real position, valid while it is over an X window."""
    v = [C.c_ulong(), C.c_ulong()] + [C.c_int() for _ in range(4)] + [C.c_uint()]
    X.XQueryPointer(D, C.c_ulong(X.XDefaultRootWindow(D)), *map(C.byref, v)); return v[2].value, v[3].value
def aim(x, y):
    """Moves and makes sure it got there: adding or removing a monitor moves the pointer. Better no click than a wrong one."""
    for n in range(12):
        move(x, max(y, 200)); move(x, y); time.sleep(.05); p = where()          # GNOME has a barrier at the end of its top bar
        if abs(p[0] - x) < 2 and abs(p[1] - y) < 2: return True
        if n % 4 == 3: home(); time.sleep(.2)
        else: at[:] = p
    raise SystemExit(f'the pointer is at {p}, not at {x, y}')
def button(b, down): do('NotifyPointerButton', '(ib)', b, down)
def click(x, y, b=LEFT): aim(x, y); time.sleep(.08); button(b, True); time.sleep(.05); button(b, False)
def drag(x1, y1, x2, y2, b=LEFT, n=20):
    aim(x1, y1); time.sleep(.15); button(b, True); time.sleep(.05)
    for i in range(1, n + 1): move(x1 + (x2 - x1) * i / n, y1 + (y2 - y1) * i / n)
    time.sleep(.1); button(b, False)
def wheel(n): do('NotifyPointerAxisDiscrete', '(ui)', 0, n)
def key(code): do('NotifyKeyboardKeycode', '(ub)', code, True); time.sleep(.03); do('NotifyKeyboardKeycode', '(ub)', code, False)
home()
def pan(x, y, secs):
    """Drags in circles for a while, moving about 250 times a second like a gaming mouse."""
    import math
    move(x, y); time.sleep(.15); button(LEFT, True); t0 = time.perf_counter()
    while (t := time.perf_counter() - t0) < secs: rel(x + 250 * math.sin(t * 2.5) - at[0], y + 150 * math.sin(t * 3.7) - at[1]); time.sleep(.003)
    button(LEFT, False)
