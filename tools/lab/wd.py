import ctypes as C,time,sys,os
PROJECT=os.environ.get('ARCGIS_TEST_PROJECT','TestProject')  # window title of the open project
from ctypes import wintypes as W
u=C.windll.user32; u.SetProcessDPIAware()
P=C.WINFUNCTYPE(C.c_bool,W.HWND,W.LPARAM)
def wins():
    r=[]
    def f(h,l):
        if u.IsWindowVisible(h):
            b=C.create_unicode_buffer(200);u.GetWindowTextW(h,b,200);q=W.RECT();u.GetWindowRect(h,C.byref(q));p=W.DWORD();u.GetWindowThreadProcessId(h,C.byref(p));r.append((h,b.value,q.left,q.top,q.right,q.bottom,p.value))
        return True
    u.EnumWindows(P(f),0);return r
def ping(h,ms=5000):
    v=C.c_size_t();t=time.perf_counter();ok=u.SendMessageTimeoutW(W.HWND(h),0,0,0,2,ms,C.byref(v));return (time.perf_counter()-t)*1000 if ok else -1
def click(x,y): u.SetCursorPos(x,y);time.sleep(.08);u.mouse_event(2,0,0,0,0);time.sleep(.05);u.mouse_event(4,0,0,0,0)
def wheel(x,y,n): u.SetCursorPos(x,y);u.mouse_event(0x800,0,0,n&0xffffffff,0)
def key(v): u.keybd_event(v,0,0,0);u.keybd_event(v,0,2,0)
