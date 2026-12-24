# Runs under Wine. Reads one JSON command per line, answers with one JSON line.
import sys, json; sys.path.insert(0, 'C:\\'); from wd import *
u.GetClassNameW.argtypes=[W.HWND,W.LPWSTR,C.c_int]
u.GetWindowLongW.argtypes=[W.HWND,C.c_int]
def cls(h):
    b=C.create_unicode_buffer(200);u.GetClassNameW(h,b,200);return b.value
def apid():
    k=C.windll.kernel32;k.OpenProcess.restype=W.HANDLE
    for w in wins():
        p=k.OpenProcess(0x1000,0,w[6])
        if not p: continue
        b=C.create_unicode_buffer(512);n=W.DWORD(512);k.QueryFullProcessImageNameW(W.HANDLE(p),0,b,C.byref(n));k.CloseHandle(W.HANDLE(p))
        if b.value.lower().endswith('\\arcgispro.exe'): return w[6]
def tops():
    p=apid();return [dict(h=w[0],t=w[1],r=w[2:6],c=cls(w[0]),ex=u.GetWindowLongW(w[0],-20)&0xffffffff) for w in wins() if w[6]==p]
def kids(h):
    r=[]
    def f(c,l):
        q=W.RECT();u.GetWindowRect(c,C.byref(q));r.append(dict(h=c,c=cls(c),v=bool(u.IsWindowVisible(c)),r=[q.left,q.top,q.right,q.bottom]));return True
    u.EnumChildWindows(W.HWND(h),P(f),0);return r
def key1(v,up=0): u.keybd_event(v,u.MapVirtualKeyW(v,0),2 if up else 0,0)   # real keyboards send scan codes too
def scan(ch): return hex(u.VkKeyScanW(C.c_wchar(ch))&0xffff)
US={'(':0x139,')':0x130}   # Wine answers with a keypad bracket key that keyboards don't have
def typ(s,gap=.02):
    for ch in s:
        v=US.get(ch) or u.VkKeyScanW(C.c_wchar(ch));sh=v>>8&1
        if sh: key1(16);time.sleep(.01)
        key1(v&255);time.sleep(.01);key1(v&255,1)
        if sh: time.sleep(.01);key1(16,1)
        time.sleep(gap)
def combo(*k):
    for v in k: key1(v);time.sleep(.02)
    for v in k[::-1]: key1(v,1)
def drag(a,b,c,d,n=12):
    u.SetCursorPos(a,b);time.sleep(.15);u.mouse_event(2,0,0,0,0)
    for i in range(1,n+1): u.SetCursorPos(a+(c-a)*i//n,b+(d-b)*i//n);time.sleep(.03)
    time.sleep(.1);u.mouse_event(4,0,0,0,0)
def pan(x,y,secs):
    """Drags in circles, moving the mouse about 250 times a second."""
    import math
    u.SetCursorPos(x,y);time.sleep(.2);u.mouse_event(2,0,0,0,0);t0=time.perf_counter()
    while (t:=time.perf_counter()-t0)<secs: u.SetCursorPos(int(x+250*math.sin(t*2.5)),int(y+150*math.sin(t*3.7)));time.sleep(.003)
    u.mouse_event(4,0,0,0,0)
def zoom(x,y,secs):
    t0=time.perf_counter();i=0
    while time.perf_counter()-t0<secs: wheel(x,y,120 if i//4%2 else -120);i+=1;time.sleep(.12)
def dbl(x,y): click(x,y);time.sleep(.06);click(x,y)
def rclick(x,y): u.SetCursorPos(x,y);time.sleep(.08);u.mouse_event(8,0,0,0,0);time.sleep(.05);u.mouse_event(16,0,0,0,0)
def hover(x,y): u.SetCursorPos(x-3,y);time.sleep(.05);u.SetCursorPos(x,y)
def redraw(all=1):
    for w in tops(): u.RedrawWindow(W.HWND(w['h']),None,None,1|(0x80 if all else 0))
def show(h,n): u.ShowWindow(W.HWND(h),n)
def pos(h,x,y,w,hh): u.SetWindowPos(W.HWND(h),0,x,y,w,hh,0x14)
def fore(h): u.SetForegroundWindow(W.HWND(h))
def answer(h): return ping(h,20000)   # ms until the window answers, -1 if it doesn't within 20 s
sys.stdout.reconfigure(encoding='utf-8');sys.stdin.reconfigure(encoding='utf-8')
print('"ready"',flush=True)
for line in sys.stdin:
    try: f,*a=json.loads(line);v=globals()[f](*a)
    except Exception as e: v={'error':repr(e)}
    print(json.dumps(v),flush=True)
