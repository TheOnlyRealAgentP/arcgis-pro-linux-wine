# samples pixels in the ribbon/side panels of ArcGIS Pro's main window every ~10ms; reports black intervals
import ctypes as C,sys,time,subprocess,os
x=C.CDLL('libX11.so.6');x.XOpenDisplay.restype=C.c_void_p;d=C.c_void_p(x.XOpenDisplay(None));x.XGetImage.restype=C.c_void_p
x.XGetImage.argtypes=[C.c_void_p,C.c_ulong,C.c_int,C.c_int,C.c_uint,C.c_uint,C.c_ulong,C.c_int];x.XGetPixel.argtypes=[C.c_void_p,C.c_int,C.c_int];x.XGetPixel.restype=C.c_ulong;x.XDestroyImage.argtypes=[C.c_void_p]
E=C.CFUNCTYPE(C.c_int,C.c_void_p,C.c_void_p)(lambda a,b:0);x.XSetErrorHandler(E)
win=int(sys.argv[1],16);secs=float(sys.argv[2]);pts=[(300,30),(1000,48),(100,1030),(1700,700),(1850,1060)]
mp=[(450+i*170,300+j*150) for i in range(6) for j in range(5)]
mst=None;mev=[]
t0=time.time();st=None;ev=[];n=0;slow=0;last=t0
while time.time()-t0<secs:
    k=0
    for a,b in pts:
        i=x.XGetImage(d,win,a,b,8,1,0xffffff,2)
        if i: k+=all((x.XGetPixel(i,j,0)&0xffffff)==0 for j in range(8));x.XDestroyImage(i)
    now=time.time();n+=1;slow=max(slow,now-last);last=now;blk=k>=3
    if blk and st is None: st=now
    if not blk and st is not None: ev.append(now-st);st=None
    if n%4==0:
        q=0
        for a,b in mp:
            i=x.XGetImage(d,win,a,b,8,1,0xffffff,2)
            if i: q+=all((x.XGetPixel(i,j,0)&0xffffff)==0 for j in range(8));x.XDestroyImage(i)
        mb=q>=28
        if mb and mst is None: mst=time.time()
        if mb and mst and time.time()-mst>.35 and os.environ.get('SNAP') and not globals().get('snapped'):
            snapped=1;subprocess.Popen(['import','-window',sys.argv[1],os.environ['SNAP']])
        if not mb and mst is not None:
            mev.append(time.time()-mst)
            if mev[-1]>.4: print(f'   map black {mev[-1]:.2f}s from t={mst-t0:.1f}s ({time.strftime("%H:%M:%S",time.localtime(mst))})',flush=True)
            mst=None
    time.sleep(.005)
if st: ev.append(time.time()-st)
if mst: mev.append(time.time()-mst)
a=(C.c_byte*300)();alive=x.XGetWindowAttributes(d,C.c_ulong(win),C.byref(a))
print('ALIVE at end:',bool(alive))
print(f'UI samples {n} (max gap {slow*1000:.0f}ms) black events {len(ev)} total {sum(ev):.2f}s longest {max(ev or [0])*1000:.0f}ms')
print(f'   MAP black events {len(mev)} total {sum(mev):.2f}s longest {max(mev or [0])*1000:.0f}ms')
