import ctypes as C
from ctypes.util import find_library
x=C.CDLL(find_library('X11') or 'libX11.so.6'); x.XOpenDisplay.restype=C.c_void_p; d=C.c_void_p(x.XOpenDisplay(None))
class A(C.Structure): _fields_=[(n,C.c_int) for n in 'x y w h bw depth'.split()]+[('pad',C.c_byte*200)]
x.XDefaultRootWindow.restype=C.c_ulong
def walk(w,l):
    r=C.c_ulong();p=C.c_ulong();k=C.POINTER(C.c_ulong)();n=C.c_uint()
    if not x.XQueryTree(d,C.c_ulong(w),C.byref(r),C.byref(p),C.byref(k),C.byref(n)): return
    for i in range(n.value):
        c=k[i];a=A();nm=C.c_char_p();x.XGetWindowAttributes(d,C.c_ulong(c),C.byref(a));x.XFetchName(d,C.c_ulong(c),C.byref(nm))
        if nm.value and a.w>20: print(hex(c),a.x,a.y,a.w,a.h,nm.value)
        if l<3: walk(c,l+1)
E=C.CFUNCTYPE(C.c_int,C.c_void_p,C.c_void_p)(lambda a,b:0); x.XSetErrorHandler(E)
walk(x.XDefaultRootWindow(d),0)
