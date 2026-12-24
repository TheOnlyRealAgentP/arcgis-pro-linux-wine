"""Finds out-of-date screen content in ArcGIS Pro.

check(name): photograph every ArcGIS window twice (to see what is animating),
force a full redraw, photograph again. Pixels that only the forced redraw
changed were showing something old."""
import ctypes as C, json, os, subprocess, sys, time
import numpy as np
from PIL import Image
x=C.CDLL('libX11.so.6');V=C.c_void_p;UL=C.c_ulong
class XI(C.Structure): _fields_=[('w',C.c_int),('h',C.c_int),('xo',C.c_int),('f',C.c_int),('data',V),('bo',C.c_int),('bu',C.c_int),('bb',C.c_int),('bp',C.c_int),('depth',C.c_int),('bpl',C.c_int),('bpp',C.c_int)]
x.XOpenDisplay.restype=V;x.XGetImage.restype=C.POINTER(XI);x.XGetImage.argtypes=[V,UL,C.c_int,C.c_int,C.c_uint,C.c_uint,UL,C.c_int];x.XDestroyImage.argtypes=[C.POINTER(XI)]
x.XDefaultRootWindow.argtypes=[V];x.XDefaultRootWindow.restype=UL
x.XQueryTree.argtypes=[V,UL,C.POINTER(UL),C.POINTER(UL),C.POINTER(C.POINTER(UL)),C.POINTER(C.c_uint)]
x.XGetGeometry.argtypes=[V,UL,C.POINTER(UL)]+[C.POINTER(C.c_int)]*2+[C.POINTER(C.c_uint)]*4
x.XGetWindowAttributes.argtypes=[V,UL,V];x.XFetchName.argtypes=[V,UL,C.POINTER(C.c_char_p)];x.XFree.argtypes=[V]
x.XTranslateCoordinates.argtypes=[V,UL,UL,C.c_int,C.c_int,C.POINTER(C.c_int),C.POINTER(C.c_int),C.POINTER(UL)]
ERR=C.CFUNCTYPE(C.c_int,V,V)(lambda a,b:0);x.XSetErrorHandler(ERR)
if os.environ.get('DISPLAY') in (None,':0'): sys.exit('refusing to run on the real desktop')
D=V(x.XOpenDisplay(None));ROOT=x.XDefaultRootWindow(D)
def kids(w):
    r,p,k,n=UL(),UL(),C.POINTER(UL)(),C.c_uint()
    if not x.XQueryTree(D,w,C.byref(r),C.byref(p),C.byref(k),C.byref(n)): return []
    v=[k[i] for i in range(n.value)]
    if n.value: x.XFree(C.cast(k,V))
    return v
def name(w):
    s=C.c_char_p();x.XFetchName(D,w,C.byref(s));return (s.value or b'').decode('utf8','replace')
def geo(w):
    r,a,b,c,d,e,f=UL(),C.c_int(),C.c_int(),C.c_uint(),C.c_uint(),C.c_uint(),C.c_uint()
    if not x.XGetGeometry(D,w,C.byref(r),C.byref(a),C.byref(b),C.byref(c),C.byref(d),C.byref(e),C.byref(f)): return None
    q,s,t=C.c_int(),C.c_int(),UL();x.XTranslateCoordinates(D,w,ROOT,0,0,C.byref(q),C.byref(s),C.byref(t))
    return q.value,s.value,c.value,d.value
def mapped(w):
    b=(C.c_int*80)();x.XGetWindowAttributes(D,w,b);return b[23]==2      # map_state, 64-bit layout
def windows():
    """Top-level application windows: [(id, title, (x,y,w,h))], bottom to top."""
    out=[]
    def walk(w,depth):
        for k in kids(w):
            g=geo(k)
            if not g or g[2]<20 or g[3]<20 or not mapped(k): continue
            n=name(k)
            if n=='mutter guard window': continue
            if n or depth: out.append((k,n,g))
            else: walk(k,1)
    walk(ROOT,0);return out
def grab(w):
    g=geo(w)
    if not g: return None
    i=x.XGetImage(D,w,0,0,g[2],g[3],0xffffff,2)
    if not i: return None
    c=i.contents;a=np.frombuffer(C.string_at(c.data,c.bpl*c.h),np.uint8).reshape(c.h,c.bpl//4,4)[:,:c.w,:3].copy()
    x.XDestroyImage(i);return a
class Agent:
    def __init__(s):
        P=os.environ['WINEPREFIX'];e=dict(os.environ,WINEDEBUG='-all',WINEDLLOVERRIDES='winemenubuilder.exe=d')
        s.p=subprocess.Popen(['wine',P+'/drive_c/Program Files/ArcGIS/Pro/bin/Python/envs/arcgispro-py3/python.exe','-u','C:\\agent.py'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,env=e,text=True);s.rd()
    def rd(s):
        l=s.p.stdout.readline()
        if not l: raise SystemExit('agent ended')
        return json.loads(l)
    def __getattr__(s,f):
        def c(*a): s.p.stdin.write(json.dumps([f,*a])+'\n');s.p.stdin.flush();return s.rd()
        return c
OUT=os.environ.get('OUT','.');rows=[]
def diff(a,b): return None if a is None or b is None or a.shape!=b.shape else (np.abs(a.astype(np.int16)-b).max(2)>24)
def check(ag,label,settle=1.0,limit=400,keep=False,quiet=3.0):
    """Returns number of stale pixels over all windows."""
    # Wait until nothing has changed for `quiet` seconds, so slow loading is not mistaken for staleness.
    time.sleep(settle);t0=time.time();last=None;since=t0
    while time.time()-t0<12 and time.time()-since<quiet:
        W0=windows();B={w:grab(w) for w,_,_ in W0}
        if last is None or set(last)!=set(B) or any((d:=diff(last[w],B[w])) is None or d.sum()>limit for w in B): since=time.time()
        last=B;time.sleep(.25)
    A=B;W0=windows();time.sleep(.3);B={w:grab(w) for w,_,_ in W0};A={w:A.get(w) for w in B}
    ag.redraw();time.sleep(.6);E={w:grab(w) for w,_,_ in W0};time.sleep(.4);F={w:grab(w) for w,_,_ in W0};total=0;note=[]
    for w,n,g in W0:
        mv,d,mv2=diff(A[w],B[w]),diff(B[w],E[w]),diff(E[w],F[w])
        if mv is None or d is None: continue
        still=~mv if mv2 is None else ~(mv|mv2)
        s=d&still;c=int(s.sum());blk=float((B[w].max(2)==0).mean())
        if c>limit or blk>.5:
            ys,xs=np.nonzero(s);bb=(int(xs.min()),int(ys.min()),int(xs.max()),int(ys.max())) if c else None
            note.append(f'{n[:22] or hex(w)}: stale {c}px {bb} black {blk:.0%}');total+=c
            t=f'{OUT}/st-{label}-{len(note)}';Image.fromarray(B[w][:,:,::-1]).save(t+'a.png');Image.fromarray(E[w][:,:,::-1]).save(t+'b.png')
    if keep or os.environ.get('KEEP'):
        for i,(w,n,g) in enumerate(W0):
            if F[w] is not None and g[2]*g[3]>40000: Image.fromarray(F[w][:,:,::-1]).save(f'{OUT}/k-{label}-{i}.png')
    rows.append((label,total));print(f'{label:26} {"STALE" if total else "ok":6}','; '.join(note) or f'{len(W0)} windows',flush=True);return total
def main_window(ag): return next((w for w in ag.tops() if w['r'][2]-w['r'][0]>900 and w['c'].startswith('HwndWrapper') and w['t'] and 'Hidden' not in w['t'] and 'Shadow' not in w['t']),None)
def summary(): print(f'{sum(1 for r in rows if r[1])} of {len(rows)} checks stale, {sum(r[1] for r in rows)} px')
