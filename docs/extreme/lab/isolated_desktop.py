"""Existing laptop test helper, restricted to an invisible desktop and panel coordinates."""

import os, subprocess, time
import ctypes as c
from ctypes import wintypes as w

u = c.windll.user32
k = c.windll.kernel32
U = c.c_uint32


class L(c.Structure):
    _fields_ = [("lo", U), ("hi", c.c_int32)]


class S(c.Structure):
    _fields_ = [("adapter", L), ("id", U), ("mode", U), ("flags", U)]


class T(c.Structure):
    _fields_ = [
        ("adapter", L),
        ("id", U),
        ("mode", U),
        ("tech", U),
        ("rot", U),
        ("scale", U),
        ("rate", U * 2),
        ("scan", U),
        ("available", w.BOOL),
        ("flags", U),
    ]


class P(c.Structure):
    _fields_ = [("s", S), ("t", T), ("flags", U)]


class H(c.Structure):
    _fields_ = [("type", U), ("size", U), ("adapter", L), ("id", U)]


class SN(c.Structure):
    _fields_ = [("hdr", H), ("name", w.WCHAR * 32)]


class TN(c.Structure):
    _fields_ = [
        ("hdr", H),
        ("flags", U),
        ("tech", U),
        ("mfg", w.WORD),
        ("product", w.WORD),
        ("inst", U),
        ("name", w.WCHAR * 64),
        ("path", w.WCHAR * 128),
    ]


class MI(c.Structure):
    _fields_ = [
        ("size", U),
        ("rect", w.RECT),
        ("work", w.RECT),
        ("flags", U),
        ("name", w.WCHAR * 32),
    ]


def displays():
    u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
    n, m = U(), U()
    assert u.GetDisplayConfigBufferSizes(2, c.byref(n), c.byref(m)) == 0
    paths = (P * n.value)()
    modes = c.create_string_buffer(64 * m.value)
    assert u.QueryDisplayConfig(2, c.byref(n), paths, c.byref(m), modes, None) == 0
    info = {}
    for p in paths[: n.value]:
        sn = SN()
        sn.hdr = H(1, c.sizeof(sn), p.s.adapter, p.s.id)
        tn = TN()
        tn.hdr = H(2, c.sizeof(tn), p.t.adapter, p.t.id)
        assert (
            u.DisplayConfigGetDeviceInfo(c.byref(sn))
            == u.DisplayConfigGetDeviceInfo(c.byref(tn))
            == 0
        )
        info[sn.name] = dict(panel=tn.name, tech=p.t.tech)

    @c.WINFUNCTYPE(w.BOOL, w.HMONITOR, w.HDC, c.POINTER(w.RECT), w.LPARAM)
    def cb(h, dc, r, l):
        mi = MI()
        mi.size = c.sizeof(mi)
        assert u.GetMonitorInfoW(h, c.byref(mi))
        i = info[mi.name]
        i["rect"] = [getattr(mi.rect, x) for x in ("left", "top", "right", "bottom")]
        i["work"] = [getattr(mi.work, x) for x in ("left", "top", "right", "bottom")]
        i["primary"] = bool(mi.flags & 1)
        return True

    u.EnumDisplayMonitors(0, None, cb, 0)
    return info


mon = [e for e in displays().values() if e["tech"] in (6, 11, 0x80000000)]
assert len(mon) == 1
M = mon[0]
X, Y, R, B = M["work"]
assert R - X >= 1280
desktop = "RnotePlusLab" + os.urandom(10).hex()
u.CreateDesktopW.restype = w.HANDLE
desk = u.CreateDesktopW(desktop, None, None, 0, 0x01FF, None)
if not desk or not u.SetThreadDesktop(w.HANDLE(desk)):
    raise c.WinError()


class SI(c.Structure):
    _fields_ = [
        ("cb", w.DWORD),
        ("reserved", w.LPWSTR),
        ("desktop", w.LPWSTR),
        ("title", w.LPWSTR),
        ("x", w.DWORD),
        ("y", w.DWORD),
        ("cx", w.DWORD),
        ("cy", w.DWORD),
        ("xc", w.DWORD),
        ("yc", w.DWORD),
        ("fill", w.DWORD),
        ("flags", w.DWORD),
        ("show", w.WORD),
        ("n", w.WORD),
        ("r", w.LPVOID),
        ("stdin", w.HANDLE),
        ("stdout", w.HANDLE),
        ("stderr", w.HANDLE),
    ]


class PI(c.Structure):
    _fields_ = [
        ("process", w.HANDLE),
        ("thread", w.HANDLE),
        ("pid", w.DWORD),
        ("tid", w.DWORD),
    ]


class Child:
    def __init__(self, args, env, stderr, stdout):
        import msvcrt

        self.pi = PI()
        si = SI()
        si.cb = c.sizeof(si)
        si.desktop = desktop
        si.flags = 0x104
        si.x = X + 140
        si.y = Y + 100
        handle = msvcrt.get_osfhandle(stderr.fileno())
        os.set_handle_inheritable(handle, True)
        si.stdout = si.stderr = handle
        block = c.create_unicode_buffer(
            "\0".join(
                f"{key}={v}"
                for key, v in sorted(env.items(), key=lambda kv: kv[0].upper())
            )
            + "\0\0"
        )
        cmd = c.create_unicode_buffer(subprocess.list2cmdline([str(a) for a in args]))
        if not k.CreateProcessW(
            str(args[0]),
            cmd,
            None,
            None,
            True,
            0x400,
            block,
            None,
            c.byref(si),
            c.byref(self.pi),
        ):
            raise c.WinError()
        k.CloseHandle(w.HANDLE(self.pi.thread))
        self.pid = self.pi.pid

    def wait(self, t):
        assert k.WaitForSingleObject(w.HANDLE(self.pi.process), int(t * 1000)) == 0
        k.CloseHandle(w.HANDLE(self.pi.process))

    def poll(self):
        ec = w.DWORD()
        k.GetExitCodeProcess(w.HANDLE(self.pi.process), c.byref(ec))
        return ec.value


def on_panel(h):
    r = w.RECT()
    u.GetWindowRect(h, c.byref(r))
    if not u.IsZoomed(h) and not (
        X <= r.left and r.right <= R and Y <= r.top and r.bottom <= B
    ):
        u.SetWindowPos(h, 0, X + 100, Y + 100, 0, 0, 0x15)
        time.sleep(0.45)
