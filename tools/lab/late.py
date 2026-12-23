"""Counts full frames that reach the screen one frame late.
Moves the mouse on and off a menu entry on ArcGIS Pro's Settings page, asks for
exactly one full redraw, and checks that the newest picture is what is shown."""
from stale import *
ag=Agent();N=int(sys.argv[1]) if len(sys.argv)>1 else 15
def shot(): return grab([w for w in windows() if w[1]=='ArcGIS Pro'][-1][0])
for w in ag.tops():
    if w['t']=='ArcGIS Pro': ag.show(w['h'],3);ag.fore(w['h']);time.sleep(2)
def region(a): return a[290:330,0:160]
def settle(): [(ag.redraw(),time.sleep(.35)) for _ in range(4)]
ag.hover(900,800);time.sleep(.6)
if (np.abs(region(shot()).astype(int)-255).mean()<12): ag.click(80,307);time.sleep(4);ag.hover(900,800);time.sleep(.6)
ref=[]
for p in ((900,800),(80,312)): ag.hover(*p);time.sleep(.6);settle();ref.append(region(shot()))
changed=int(diff(*ref).sum());print('reference pictures differ by',changed,'px')
if changed<100: raise SystemExit('INVALID: the menu entry did not change, so late frames could not be seen')
late=[0,0]
for i in range(N*2):
    k=i%2^1;ag.hover(*((900,800),(80,312))[k]);time.sleep(.6)
    before=diff(region(shot()),ref[k]).sum()>30;ag.redraw();time.sleep(.45);after=diff(region(shot()),ref[k]).sum()>30
    late[0]+=before;late[1]+=after
print(f'{N*2} rounds: partial update missing {late[0]}, full frame late {late[1]}')
