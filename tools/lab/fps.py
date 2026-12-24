"""Frame rate while panning and zooming the open map. Needs ARCGIS_PRESENT_LOG set for ArcGIS Pro
and the hidden desktop's DBUS_SESSION_BUS_ADDRESS.
Usage: fps.py LOGFILE [seconds]"""
import re
from stale import *
import mouse   # a real pointer: ArcGIS ignores drags injected with mouse_event
log=sys.argv[1];secs=float(sys.argv[2]) if len(sys.argv)>2 else 6
def frames():
    r={}
    for m in re.finditer(r'arcgis-present: ([\d.]+) window (\w+) drawn \S+ waited ([\d.]+)',open(log,errors='replace').read()): r.setdefault(m[2],[]).append((float(m[1]),float(m[3])))
    return r
def report(name,a,b):
    for k,v in b.items():
        t=np.array([x[0] for x in v[len(a.get(k,[])):]]);w=[x[1] for x in v[len(a.get(k,[])):]]
        if len(t)<20: continue
        g=np.diff(t);print(f'{name:6} window {k}: {len(t)/((t[-1]-t[0])/1000):6.1f} fps avg, frame time median {np.median(g):5.1f} ms, 99th {np.percentile(g,99):6.1f} ms, wait avg {np.mean(w):5.2f} ms')
ag=Agent();m=main_window(ag);r=m['r'];cx,cy=(r[0]+r[2])//2,(r[1]+r[3])//2+60
for name,f in (('pan',lambda:mouse.pan(cx,cy,secs)),('zoom',lambda:ag.zoom(cx,cy,secs))):
    a=frames();f();b=frames();report(name,a,b);time.sleep(2)
