import sys,random;sys.path.insert(0,'C:\\');from wd import *
random.seed(int(sys.argv[1]) if len(sys.argv)>1 else 1)
h=[w for w in wins() if w[1]==PROJECT][0][0];H=W.HWND(h);u.SetForegroundWindow(H);u.ShowWindow(H,3);time.sleep(1);bad=0;t0=time.time();n=0
while time.time()-t0<52:
    r=random.random();n+=1
    if os.environ.get('STRESS_LOG'): print(f'  t={time.time()-t0:.1f} {time.strftime("%H:%M:%S")} '+('tab' if r<.6 else 'zoom' if r<.8 else 'resize' if r<.9 else 'minimise'),flush=True)
    if r<.6: click(random.choice([400,550,650]),186);time.sleep(random.choice([.1,.3,.7]))
    elif r<.8: wheel(850,600,random.choice([120,-120]));time.sleep(.1)
    elif r<.9:
        u.ShowWindow(H,9)
        for i in range(6): u.SetWindowPos(H,0,10,10,random.randint(1100,1900),random.randint(650,1060),0x14);time.sleep(.08)
        u.ShowWindow(H,3);time.sleep(.2)
    else: u.ShowWindow(H,6);time.sleep(.3);u.ShowWindow(H,3);time.sleep(.3)
    if not u.IsWindow(H): print('WINDOW GONE after',n,round(time.time()-t0),flush=True);break
    if ping(h,8000)<0: bad+=1
print('actions',n,'hangs>8s',bad)
