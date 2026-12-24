"""Long session: works in the open project without a break and writes one line of measurements a minute.
Usage: soak.py LOGFILE OUT.csv MINUTES TABX[,TABX...]     (tab positions in the maximised 1920x1080 window)
LOGFILE is the launcher's log; with ARCGIS_PRESENT_LOG=1 it holds the frame times."""
import re, glob
from stale import *
import mouse   # a real pointer: ArcGIS ignores drags injected with mouse_event
log,out,minutes=sys.argv[1],sys.argv[2],float(sys.argv[3]);tabs=[int(v) for v in sys.argv[4].split(',')]
PRE=os.environ['WINEPREFIX']
def procs():
    """Processes of this copy of ArcGIS: {name: pid} for the ones worth watching."""
    r={}
    for d in glob.glob('/proc/[0-9]*'):
        try:
            if ('WINEPREFIX='+PRE).encode() not in open(d+'/environ','rb').read().split(b'\0'): continue
            n=open(d+'/comm').read().strip()
        except OSError: continue
        if n in ('ArcGISPro.exe','wineserver','Xwayland','mutter','arcgis-repaint.'): r[n]=int(d[6:])
    return r
def mem(pid):
    s=open(f'/proc/{pid}/smaps_rollup').read();g=lambda k:int(re.search(k+r':\s+(\d+)',s)[1])//1024
    return g('Pss')+g('SwapPss')
def threads(pid): return len(os.listdir(f'/proc/{pid}/task'))
def fds(pid): return len(os.listdir(f'/proc/{pid}/fd'))
def nwin(w=ROOT): return 1+sum(nwin(k) for k in kids(w))
def fps(secs):
    """Average and 99th percentile frame time of the busiest window while panning."""
    pos=os.path.getsize(log);mouse.pan(850,600,secs);r={}
    with open(log,errors='replace') as f:
        f.seek(pos)
        for m in re.finditer(r'arcgis-present: ([\d.]+) window (\w+) drawn',f.read()): r.setdefault(m[2],[]).append(float(m[1]))
    t=np.array(max(r.values(),key=len)) if r else np.zeros(1)
    if len(t)<20: return 0,0
    return len(t)/((t[-1]-t[0])/1000),float(np.percentile(np.diff(t),99))
ag=Agent();m=main_window(ag);ag.fore(m['h']);ag.show(m['h'],3);time.sleep(2)
cols='minute actions reply_ms fps p99_ms arcgis_mb server_mb xwayland_mb threads fds xwindows stale dialogs'.split()
f=open(out,'w');print(','.join(cols),file=f,flush=True);t0=time.time();n=0;c=0;stale=0
def step(name,*a): 
    global n
    n+=1;getattr(ag,name)(*a)
while time.time()-t0<minutes*60:
    c+=1;end=t0+c*60
    if not main_window(ag): print('MAIN WINDOW GONE',round((time.time()-t0)/60,1),'min',flush=True);break
    for x_ in tabs: step('click',x_,186);time.sleep(1.5)
    step('click',tabs[0],186);time.sleep(2);rate,p99=fps(3)
    step('zoom',850,600,3);step('hover',900,500);time.sleep(1)
    if c%3==0: step('combo',0x1B);time.sleep(1);step('click',38,49);time.sleep(3);step('click',62,432);time.sleep(4);step('combo',0x1B);time.sleep(1);step('combo',0x1B);time.sleep(1)   # Options
    if c%4==0: step('show',m['h'],6);time.sleep(1);step('show',m['h'],3);time.sleep(1)                                    # minimise
    if c%5==0: step('combo',0x11,0x53);time.sleep(3)                                                                        # Ctrl+S
    if c%10==0: stale+=check(ag,f'soak-{c}')>0
    extra=[w['t'] for w in ag.tops() if w['t'] and w['h']!=m['h'] and 'Hidden' not in w['t'] and 'Shadow' not in w['t']]
    t=time.time();ag.fore(m['h']);ms=max(ag.answer(m['h']) for _ in range(3));P=procs();a=P.get('ArcGISPro.exe')
    if not a: print('ARCGIS ENDED',round((time.time()-t0)/60,1),'min',flush=True);break
    row=[c,n,round(ms,1),round(rate),round(p99,1),mem(a),mem(P['wineserver']) if 'wineserver' in P else 0,mem(P['Xwayland']) if 'Xwayland' in P else 0,threads(a),fds(a),nwin(),stale,'|'.join(extra)]
    print(','.join(map(str,row)),file=f,flush=True)
    while time.time()<end: step('zoom',850,600,1);time.sleep(.5);step('click',tabs[n%len(tabs)],186);time.sleep(1.5)
print('finished',c,'minutes',n,'actions',stale,'stale checks',flush=True)
