"""Asks the X server about a monitor that doesn't exist, as Wine does when one has just been unplugged.
Without the layer the program ends there. With it, only this kind of error is dropped.
Usage: monitor-error.py [bad-window]     with VK_INSTANCE_LAYERS set or not"""
import ctypes as C, sys
x = C.CDLL('libX11.so.6'); r = C.CDLL('libXrandr.so.2'); x.XOpenDisplay.restype = C.c_void_p; x.XDefaultRootWindow.restype = C.c_ulong
d = C.c_void_p(x.XOpenDisplay(None)); root = C.c_ulong(x.XDefaultRootWindow(d))
class Info(C.Structure): _fields_ = [('type', C.c_int), ('next', C.c_void_p), ('flags', C.c_uint), ('app', C.c_void_p), ('nl', C.c_uint), ('l', C.c_void_p), ('ne', C.c_uint), ('e', C.c_void_p)]
i = C.c_void_p(); print('Vulkan instance:', C.CDLL('libvulkan.so.1').vkCreateInstance(C.byref(Info(type=1)), None, C.byref(i)), flush=True)
if 'bad-window' in sys.argv: x.XMapWindow(d, C.c_ulong(0x7fffff)); x.XSync(d, 0); print('still running after a bad window'); sys.exit()
r.XRRGetScreenResourcesCurrent.restype = r.XRRGetCrtcInfo.restype = C.c_void_p
res = C.c_void_p(r.XRRGetScreenResourcesCurrent(d, root)); print('missing monitor:', r.XRRGetCrtcInfo(d, res, C.c_ulong(0x7ffffff)), '- still running')
