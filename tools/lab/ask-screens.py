"""Runs under Wine: keeps asking Windows about the monitors, as programs do when the screens change.
Unplugging a monitor meanwhile can end this program in Wine 11 (X error BadRRCrtc)."""
import ctypes as C, sys, time
from ctypes import wintypes as W
u = C.windll.user32; secs = float(sys.argv[1]); v = C.windll.LoadLibrary('vulkan-1.dll')
class Info(C.Structure): _fields_ = [('type', C.c_int), ('next', C.c_void_p), ('flags', C.c_uint), ('app', C.c_void_p), ('nl', C.c_uint), ('l', C.c_void_p), ('ne', C.c_uint), ('e', C.c_void_p)]
i = C.c_void_p(); v.vkCreateInstance(C.byref(Info(type=1)), None, C.byref(i))          # loads Vulkan layers
class Mode(C.Structure): _fields_ = [('name', C.c_wchar * 32), ('a', W.WORD * 2), ('size', W.WORD), ('b', C.c_byte * 400)]
t0 = time.time(); n = 0
while time.time() - t0 < secs:
    for d in (r'\\.\DISPLAY1', r'\\.\DISPLAY2', r'\\.\DISPLAY3'):
        m = Mode(size=220); u.EnumDisplaySettingsW(d, -1, C.byref(m)); u.EnumDisplaySettingsW(d, -2, C.byref(m)); n += 1
    u.GetSystemMetrics(80)
print('asked', n, 'times and still running', flush=True)
