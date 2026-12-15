"""Test machine only: gives the screen a laptop's size and 150% scaling."""
import ctypes as c
import ctypes.wintypes as w
import sys, time

user = c.windll.user32
user.SetProcessDpiAwarenessContext(c.c_void_p(-4))


class Mode(c.Structure):
    _fields_ = [("name", c.c_wchar * 32), ("spec", w.WORD), ("driver", w.WORD), ("size", w.WORD), ("extra", w.WORD), ("fields", w.DWORD),
                ("x", c.c_long), ("y", c.c_long), ("orient", w.DWORD), ("fixed", w.DWORD), ("color", c.c_short), ("duplex", c.c_short),
                ("yres", c.c_short), ("tt", c.c_short), ("collate", c.c_short), ("form", c.c_wchar * 32), ("log", w.WORD), ("bits", w.DWORD),
                ("width", w.DWORD), ("height", w.DWORD), ("flags", w.DWORD), ("freq", w.DWORD), ("rest", w.DWORD * 8)]


m = Mode()
m.size = c.sizeof(Mode)
user.EnumDisplaySettingsW(None, -1, c.byref(m))
m.width, m.height, m.fields = 1920, 1080, 0x80000 | 0x100000
print("resolution:", user.ChangeDisplaySettingsW(c.byref(m), 0), "(0 is good)")
time.sleep(2)
for step in (2, 1):
    user.SystemParametersInfoW(0x9F, step, None, 1)
    time.sleep(3)
    dpi = user.GetDpiForWindow(user.FindWindowW("Shell_TrayWnd", None))
    print("screen:", user.GetSystemMetrics(0), "x", user.GetSystemMetrics(1), "scaling:", dpi * 100 // 96, "%")
    if dpi > 96:
        sys.exit(0)
sys.exit("the scaling did not change")
