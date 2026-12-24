#!/bin/bash
# shell.sh "WxH WxH ..." SCRIPT : runs SCRIPT inside a hidden, full GNOME Shell with these monitors.
# It has its own message bus that can't start any services, and throwaway settings, so the real session isn't touched.
[ "$1" = inner ] || { D=$(mktemp -d); mkdir -p "$D/glib-2.0/settings"
    printf "[org/gnome/shell]\nwelcome-dialog-last-shown-version='99'\ndisable-user-extensions=true\n\n[org/gnome/mutter]\ndynamic-workspaces=false\n\n[org/gnome/desktop/wm/preferences]\nnum-workspaces=1\n\n[org/gnome/desktop/interface]\nenable-hot-corners=false\n\n[org/gnome/desktop/session]\nidle-delay=uint32 0\n" > "$D/glib-2.0/settings/keyfile"
    echo "<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth><policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>" > "$D/bus.conf"
    env -u DISPLAY -u WAYLAND_DISPLAY -u XAUTHORITY GSETTINGS_BACKEND=keyfile XDG_CONFIG_HOME="$D" LAB="$D" dbus-run-session --config-file="$D/bus.conf" -- bash "$0" inner "$@"; r=$?; rm -rf -- "${D:?}"; exit $r; }
shift; M=(); for m in $1; do M+=(--virtual-monitor "$m"); done
gnome-shell --headless --wayland "${M[@]}" > "$LAB/shell.log" 2>&1 & G=$!
for i in $(seq 60); do sleep .25; n=$(sed -nE 's/.*Using public X11 display (:[0-9]+).*/\1/p' "$LAB/shell.log"); [ -n "$n" ] && break; done
[ -z "$n" ] && { cat "$LAB/shell.log"; kill $G; exit 1; }; export DISPLAY=$n
for a in $(ls -t /run/user/$UID/.mutter-Xwaylandauth.*); do export XAUTHORITY=$a; xrandr --current >/dev/null 2>&1 && break; done      # the key file that opens this display
sleep 1.5; python3 - <<'P'

from gi.repository import Gio, GLib
b=Gio.bus_get_sync(Gio.BusType.SESSION);N='org.gnome.Mutter.RemoteDesktop';c=lambda p,i,n,a=None:b.call_sync(N,p,i,n,a,None,0,5000).unpack()
s=c('/org/gnome/Mutter/RemoteDesktop',N,'CreateSession')[0];c(s,N+'.Session','Start')
import time
for d in (True,False): c(s,N+'.Session','NotifyKeyboardKeycode',GLib.Variant('(ub)',(1,d)));time.sleep(.05)      # Escape leaves the overview
time.sleep(.8)
P
XDG_CONFIG_HOME=$HOME/.config bash "$2"; r=$?; cp "$LAB/shell.log" "${SHELL_LOG:-/dev/null}"; kill $G; wait $G 2>/dev/null; exit $r
