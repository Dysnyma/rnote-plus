"""Windows-only. Launch ONLY disposable copies on a desktop that is never switched to."""

from isolated_desktop import Child, u, k, X, Y, R, B, M, on_panel
import ctypes as c
from ctypes import wintypes as w
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import time
import psutil
from gpu import ProcessGPU

ROOT = Path("_mesonbuild/phase4").resolve()
if not __debug__ or M["tech"] not in (6, 11, 0x80000000):
    raise RuntimeError("Need isolated desktop and laptop panel")


def window_for(pid):
    windows = []

    @c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def visit(hwnd, _):
        p = w.DWORD()
        u.GetWindowThreadProcessId(hwnd, c.byref(p))
        if p.value == pid and u.IsWindowVisible(hwnd):
            title = c.create_unicode_buffer(512)
            u.GetWindowTextW(hwnd, title, 512)
            cls = c.create_unicode_buffer(120)
            u.GetClassNameW(hwnd, cls, 120)
            if "gdk" in cls.value.lower() and "phase4-copy" in title.value:
                windows.append(hwnd)
        return True

    u.EnumWindows(visit, 0)
    return w.HWND(windows[0]) if windows else None


def box(hwnd):
    r = w.RECT()
    if not u.GetWindowRect(hwnd, c.byref(r)):
        raise c.WinError()
    return [r.left, r.top, r.right, r.bottom]


def details(h):
    rect = box(h)
    bounds = w.RECT()
    result = c.windll.dwmapi.DwmGetWindowAttribute(
        h, 9, c.byref(bounds), c.sizeof(bounds)
    )
    client = w.RECT()
    u.GetClientRect(h, c.byref(client))
    return dict(
        rect=rect,
        client=[client.right, client.bottom],
        dwm=(
            [bounds.left, bounds.top, bounds.right, bounds.bottom]
            if not result
            else None
        ),
        style=hex(u.GetWindowLongW(h, -16) & 0xFFFFFFFF),
        maximized=bool(u.IsZoomed(h)),
        dpi=u.GetDpiForWindow(h),
    )


def test(folder, label, n, monitor, trial, cycle=False):
    run = folder / f"{label}-{n}-{monitor}-{trial}"
    if (run / "results.json").exists():
        return
    run.mkdir()
    runtime = ROOT / ("gtk-" + label) / "runtime"
    source = Path(os.environ["RNOTE_FIXTURES"]) / f"spread/spread-{n}.rnote"
    sample = run / "phase4-copy.rnote"
    shutil.copyfile(source, sample)
    digest = hashlib.sha256(sample.read_bytes()).hexdigest()
    for name in ["cache", "config", "data", "local"]:
        (run / name).mkdir()
    if monitor:
        (run / "monitor").touch()
    env = dict(
        os.environ,
        PATH=os.environ["SystemRoot"] + "/System32",
        XDG_CONFIG_HOME=str(run / "config"),
        XDG_DATA_HOME=str(run / "data"),
        XDG_CACHE_HOME=str(run / "cache"),
        LOCALAPPDATA=str(run / "local"),
        DBUS_SESSION_BUS_ADDRESS="disabled:",
        RNOTE_LAB_DIR=str(run),
        RUST_LOG="warn",
    )
    for key in ("FONTCONFIG_PATH", "FONTCONFIG_FILE", "PANGOCAIRO_BACKEND"):
        env.pop(key, None)
    for _ in range(60):
        if (
            psutil.cpu_percent(0.5) < 45
            and psutil.virtual_memory().available
            > (3500 if n >= 100000 else 1900) * 2**20
        ):
            break
    else:
        raise RuntimeError("Wait for system to be idle")
    print(run.name, flush=True)
    start = time.perf_counter()
    with (run / "app.log").open("wb") as log:
        child = Child([runtime / "bin/rnote-plus-extreme.exe", sample], env, log, log)
        meter = None
        try:
            process = psutil.Process(child.pid)
            while True:
                hwnd = window_for(child.pid)
                if hwnd:
                    break
                if time.perf_counter() - start > 55 or child.poll() != 259:
                    raise RuntimeError(("Window not available", child.poll()))
                time.sleep(0.05)
            found = time.perf_counter() - start
            on_panel(hwnd)
            if u.IsZoomed(hwnd):
                u.PostMessageW(hwnd, 0x0112, 0xF120, 0)
                time.sleep(0.5)
            assert u.SetWindowPos(hwnd, 0, X + 100, Y + 100, 1800, 1220, 0x14)
            time.sleep(0.6)
            x, y, r, b = box(hwnd)
            assert X <= x < r <= R and Y <= y < b <= B
            states = [details(hwnd)]
            if cycle:
                # Ask only the disposable window which nonclient targets it exposes.
                hits = []
                for x0 in range(r - 270, r - 8, 6):
                    result = c.c_size_t()
                    xy = (x0 & 65535) | (((y + 26) & 65535) << 16)
                    if u.SendMessageTimeoutW(
                        hwnd, 0x84, 0, xy, 2, 200, c.byref(result)
                    ):
                        hits.append([r - x0, result.value])
                states[0]["hit_test"] = hits
                for command in [0xF030, 0xF120] * 5:
                    assert u.PostMessageW(hwnd, 0x0112, command, 0)
                    time.sleep(0.8)
                    states.append(details(hwnd))
                assert u.SetWindowPos(
                    hwnd, 0, X + 2, Y + 25, (R - X) // 2, B - Y - 50, 0x14
                )
                time.sleep(0.55)
                states.append(details(hwnd))
                assert u.SetWindowPos(hwnd, 0, X + 100, Y + 100, 1800, 1220, 0x14)
            time.sleep(1)
            meter = ProcessGPU(child.pid)
            counters = []
            last = 0
            (run / "go").touch()
            samples = []
            while child.poll() == 259:
                elapsed = time.perf_counter() - start
                if elapsed > 100 or psutil.virtual_memory().available < 900 * 2**20:
                    raise RuntimeError(("Resource limit", elapsed))
                try:
                    if elapsed - last >= 1:
                        counters.append(
                            [round(elapsed, 4), meter.sample(), psutil.cpu_percent()]
                        )
                        last = elapsed
                    info = process.memory_info()
                    times = process.cpu_times()
                    samples.append(
                        [
                            round(elapsed, 4),
                            info.rss,
                            info.private,
                            info.peak_wset,
                            times.user + times.system,
                            [
                                [t.id, t.user_time + t.system_time]
                                for t in process.threads()
                            ],
                        ]
                    )
                except psutil.NoSuchProcess:
                    break
                time.sleep(0.25)
            assert (run / "done").exists(), child.poll()
            assert len((run / "frames.csv").read_text().splitlines()) == 481
            if monitor:
                assert (run / "monitor.csv").is_file()
            assert hashlib.sha256(sample.read_bytes()).hexdigest() == digest
            (run / "results.json").write_text(
                json.dumps(
                    dict(
                        revision=(runtime.parent / "revision").read_text(),
                        monitor=monitor,
                        n=n,
                        trial=trial,
                        backend=(run / "backend").read_text(),
                        title_ready_s=found,
                        window=states,
                        hash=digest,
                        samples=samples,
                        counters=counters,
                    )
                )
            )
        finally:
            if child.poll() == 259:
                k.TerminateProcess(w.HANDLE(child.pi.process), 1)
            child.wait(10)
            if meter:
                meter.close()


if __name__ == "__main__":
    folder = ROOT / sys.argv[1]
    folder.mkdir(exist_ok=True)
    for trial in range(1, int(sys.argv[2]) + 1):
        for n in map(int, sys.argv[3].split(",")):
            for spec in sys.argv[4:][:: (-1) ** trial]:
                test(
                    folder,
                    spec.split(":")[0],
                    n,
                    int(spec.endswith(":on")),
                    trial,
                    spec.endswith(":windows"),
                )
