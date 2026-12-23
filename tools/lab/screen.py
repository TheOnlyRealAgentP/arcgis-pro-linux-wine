#!/usr/bin/env python3
"""screen.py OUT.png            picture of what a hidden GNOME desktop really shows
screen.py FOLDER SECONDS     every changed frame for that long, as FOLDER/0001.jpg and so on
Uses the desktop's own screen recording, so it includes every window as composited.
Needs the hidden desktop's DBUS_SESSION_BUS_ADDRESS."""
import sys, subprocess
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
S = 'org.gnome.Mutter.ScreenCast'
def call(path, iface, name, args=None):
    return bus.call_sync(S, path, iface, name, args, None, 0, 5000).unpack()
session = call('/org/gnome/Mutter/ScreenCast', S, 'CreateSession', GLib.Variant('(a{sv})', ({},)))[0]
mon = bus.call_sync('org.gnome.Mutter.DisplayConfig', '/org/gnome/Mutter/DisplayConfig', 'org.gnome.Mutter.DisplayConfig',
    'GetCurrentState', None, None, 0, 5000).unpack()[1]
stream = call(session, S + '.Session', 'RecordMonitor', GLib.Variant('(sa{sv})', (mon[0][0][0], {'cursor-mode': GLib.Variant('u', 0)})))[0]
loop = GLib.MainLoop(); node = []
bus.signal_subscribe(S, S + '.Stream', 'PipeWireStreamAdded', stream, None, 0, lambda *a: (node.append(a[5].unpack()[0]), loop.quit()))
GLib.timeout_add(5000, loop.quit)
call(session, S + '.Session', 'Start'); loop.run()
if not node: sys.exit('no stream')
source = ['gst-launch-1.0', '-q', 'pipewiresrc', f'path={node[0]}']
if len(sys.argv) > 2:
    subprocess.run(['timeout', '-s', 'INT', sys.argv[2], *source, '!', 'queue', '!', 'videoconvert', '!', 'jpegenc', 'quality=90', '!',
        'multifilesink', f'location={sys.argv[1]}/%04d.jpg'], capture_output=True)
else:
    r = subprocess.run(['timeout', '8', *source, 'num-buffers=1', '!', 'videoconvert', '!', 'pngenc', '!', 'filesink', f'location={sys.argv[1]}'],
        capture_output=True, text=True)
    print(sys.argv[1], 'ok' if r.returncode == 0 else r.stderr[-300:])
