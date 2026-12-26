"""Read Windows performance counters. Retain only the disposable app's PID."""

import ctypes as c

pdh = c.WinDLL("pdh")
handle = c.c_void_p


class Value(c.Structure):
    _fields_ = [("status", c.c_uint32), ("number", c.c_double)]


class Entry(c.Structure):
    _fields_ = [("name", c.c_wchar_p), ("value", Value)]


class ProcessGPU:
    def __init__(self, pid):
        self.pid = "pid_" + str(pid) + "_"
        self.query = handle()
        self.handles = {}
        if pdh.PdhOpenQueryW(None, 0, c.byref(self.query)):
            return
        for key, path in [
            ("engines", r"\GPU Engine(*)\Utilization Percentage"),
            ("dedicated", r"\GPU Process Memory(*)\Dedicated Usage"),
            ("shared", r"\GPU Process Memory(*)\Shared Usage"),
        ]:
            counter = handle()
            if not pdh.PdhAddEnglishCounterW(self.query, path, 0, c.byref(counter)):
                self.handles[key] = counter
        pdh.PdhCollectQueryData(self.query)

    def close(self):
        if self.query:
            pdh.PdhCloseQuery(self.query)
            self.query = None

    def sample(self):
        readings = {}
        if not self.query or pdh.PdhCollectQueryData(self.query):
            return readings
        for key, counter in self.handles.items():
            size, count = c.c_uint32(), c.c_uint32()
            read = pdh.PdhGetFormattedCounterArrayW
            read(counter, 512, c.byref(size), c.byref(count), None)
            if not 0 < size.value < 32 * 2**20:
                continue
            buf = c.create_string_buffer(size.value)
            if read(counter, 512, c.byref(size), c.byref(count), buf):
                continue
            target = {}
            for entry in (Entry * count.value).from_buffer(buf):
                if entry.name.startswith(self.pid) and entry.value.status in (0, 1):
                    target[entry.name[len(self.pid) :]] = entry.value.number
            if target:
                readings[key] = target
        return readings
