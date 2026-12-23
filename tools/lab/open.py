import sys;sys.path.insert(0,'C:\\');from wd import *
t0=time.time()
while time.time()-t0<60:
    time.sleep(1)
    for w in wins():
        if w[1]=='Open Project': u.PostMessageW(W.HWND(w[0]),0x10,0,0)
        if w[1]==PROJECT: print('open after %ds'%(time.time()-t0)); sys.exit()
print('NOT OPEN',[w[1] for w in wins()])
