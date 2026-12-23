import sys;sys.path.insert(0,'C:\\');from wd import *
h=[w for w in wins() if w[1]==PROJECT][0][0];u.SetForegroundWindow(W.HWND(h));u.ShowWindow(W.HWND(h),3);time.sleep(1)
for i in range(30): click([400,550,650][i%3],186);time.sleep(.8)
print('switches 30, window alive',bool(u.IsWindow(W.HWND(h))))
