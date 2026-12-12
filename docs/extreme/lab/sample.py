"""Run the prebuilt Windows release probes sequentially, retaining raw samples."""
import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
import hashlib
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import time


kernel = c.WinDLL('kernel32', use_last_error=True)
psapi = c.WinDLL('psapi', use_last_error=True)
MIB = 1024**2
COMPILERS = {'cargo.exe', 'rustc.exe', 'ninja.exe', 'clang.exe', 'cl.exe',
             'link.exe', 'lld.exe', 'ld.exe', 'iscc.exe', 'gcc.exe', 'g++.exe'}


class ProcessEntry(c.Structure):
    _fields_ = [('size', w.DWORD), ('usage', w.DWORD), ('pid', w.DWORD),
                ('heap', c.c_size_t), ('module', w.DWORD), ('threads', w.DWORD),
                ('parent', w.DWORD), ('priority', w.LONG), ('flags', w.DWORD),
                ('name', w.WCHAR * 260)]


class MemoryStatus(c.Structure):
    _fields_ = [('length', w.DWORD), ('load', w.DWORD)] + [
        (field, c.c_uint64) for field in ('total', 'free', 'total_page', 'free_page',
                                         'total_virtual', 'free_virtual', 'free_extended')]


class ProcessMemory(c.Structure):
    _fields_ = [('size', w.DWORD), ('faults', w.DWORD)] + [
        (field, c.c_size_t) for field in ('peak_ws', 'ws', 'peak_paged', 'paged',
                                        'peak_nonpaged', 'nonpaged', 'pagefile', 'peak_pagefile',
                                        'private')]


kernel.CreateToolhelp32Snapshot.argtypes = [w.DWORD, w.DWORD]
kernel.CreateToolhelp32Snapshot.restype = w.HANDLE
kernel.Process32FirstW.argtypes = [w.HANDLE, c.POINTER(ProcessEntry)]
kernel.Process32NextW.argtypes = [w.HANDLE, c.POINTER(ProcessEntry)]
kernel.CloseHandle.argtypes = [w.HANDLE]
kernel.GetSystemTimes.argtypes = [c.POINTER(w.FILETIME)] * 3
kernel.GetProcessTimes.argtypes = [w.HANDLE] + [c.POINTER(w.FILETIME)] * 4
kernel.GlobalMemoryStatusEx.argtypes = [c.POINTER(MemoryStatus)]
kernel.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
kernel.OpenProcess.restype = w.HANDLE
psapi.GetProcessMemoryInfo.argtypes = [w.HANDLE, c.POINTER(ProcessMemory), w.DWORD]


def compiler_processes():
    snapshot = kernel.CreateToolhelp32Snapshot(2, 0)
    if snapshot == c.c_void_p(-1).value:
        raise c.WinError(c.get_last_error())
    try:
        entry = ProcessEntry(size=c.sizeof(ProcessEntry))
        valid = kernel.Process32FirstW(snapshot, c.byref(entry))
        if not valid:
            raise c.WinError(c.get_last_error())
        active = set()
        while valid:
            if entry.name.lower() in COMPILERS:
                active.add(entry.name.lower())
            valid = kernel.Process32NextW(snapshot, c.byref(entry))
        return active
    finally:
        kernel.CloseHandle(snapshot)


def ticks(filetime):
    return filetime.dwLowDateTime + (filetime.dwHighDateTime << 32)


def system_times():
    values = [w.FILETIME() for _ in range(3)]
    if not kernel.GetSystemTimes(*map(c.byref, values)):
        raise c.WinError(c.get_last_error())
    idle, system, user = map(ticks, values)
    return system + user, idle


def cpu_percent(start, end):
    elapsed = end[0] - start[0]
    idle = end[1] - start[1]
    return 100 * (1 - idle / elapsed)


def available_memory():
    status = MemoryStatus(length=c.sizeof(MemoryStatus))
    if not kernel.GlobalMemoryStatusEx(c.byref(status)):
        raise c.WinError(c.get_last_error())
    return status.total // MIB, status.free // MIB


def wait_for_idle(cpu_ceiling):
    for _ in range(30):
        start = system_times()
        time.sleep(3)
        usage = cpu_percent(start, system_times())
        if usage < cpu_ceiling and not compiler_processes():
            return usage
    raise RuntimeError(f'Host did not reach <{cpu_ceiling:g}% CPU with no detected compiler processes')


def run_probe(directory, variant, mode, count, cpu_ceiling):
    idle_before = wait_for_idle(cpu_ceiling)
    env = dict(os.environ, RNOTE_LAB_MODE=mode, RNOTE_LAB_STROKES=str(count), RNOTE_LAB_SAMPLES='5')
    log_path = directory / f'{variant}-{mode}-{count}.log'
    if log_path.exists():
        raise FileExistsError(log_path)
    start = time.monotonic()
    system_start = system_times()
    compilers = set()
    peak_ws = private_high_water = 0
    process_cpu_ticks = None
    print(f'{variant} {mode} {count}; CPU before launch {idle_before:.2f}%', flush=True)
    with log_path.open('xb') as output:
        process = subprocess.Popen(
            [str(directory / f'{variant}.exe'), 'store::performance_lab::performance_lab',
             '--ignored', '--exact', '--nocapture', '--test-threads=1'],
            env=env, stdout=output, stderr=subprocess.STDOUT,
        )
        handle = kernel.OpenProcess(0x0400 | 0x0010, False, process.pid)
        try:
            check_compilers_at = start
            while process.poll() is None:
                now = time.monotonic()
                if now >= check_compilers_at:
                    compilers.update(compiler_processes())
                    check_compilers_at = now + 3
                memory = ProcessMemory(size=c.sizeof(ProcessMemory))
                if handle and psapi.GetProcessMemoryInfo(handle, c.byref(memory), memory.size):
                    peak_ws = max(peak_ws, memory.peak_ws)
                    private_high_water = max(private_high_water, memory.private)
                time.sleep(0.2)
            if handle:
                stamps = [w.FILETIME() for _ in range(4)]
                if kernel.GetProcessTimes(handle, *map(c.byref, stamps)):
                    process_cpu_ticks = ticks(stamps[2]) + ticks(stamps[3])
        except BaseException:
            process.terminate()
            process.wait()
            raise
        finally:
            if handle:
                kernel.CloseHandle(handle)

    system_end = system_times()
    compilers.update(compiler_processes())
    if process.returncode != 0 or compilers:
        raise RuntimeError(f'{log_path}: exit {process.returncode}, compilers {sorted(compilers)}')
    log = log_path.read_text(encoding='utf-8')
    measurements = re.findall(r'LAB,(\w+),(\d+),(\d+),(\d+)', log)
    if not measurements or any(int(n) != count for _, n, _, _ in measurements):
        raise RuntimeError(f'{log_path}: missing or invalid measurements')
    rows = [(variant, mode, case, int(n), int(sample), int(ns))
            for case, n, sample, ns in measurements]
    checks = re.findall(r'CHECK,(\w+),(\d+),(\d+),([0-9a-f]+)', log)
    host_cpu = cpu_percent(system_start, system_end)
    elapsed_ticks = system_end[0] - system_start[0]
    external_cpu = None if process_cpu_ticks is None else max(
        0.0, host_cpu - 100 * process_cpu_ticks / elapsed_ticks)
    observation = dict(variant=variant, mode=mode, count=count, elapsed_s=time.monotonic() - start,
                       initial_cpu_pct=idle_before, host_cpu_pct=host_cpu,
                       external_cpu_pct=external_cpu, compiler_activity=sorted(compilers),
                       peak_working_set_mib=peak_ws / MIB if peak_ws else None,
                       max_sampled_private_mib=private_high_water / MIB if private_high_water else None,
                       checks=checks)
    with (directory / 'observations.jsonl').open('a', encoding='utf-8') as output:
        print(json.dumps(observation), file=output)
    with (directory / 'samples.csv').open('a', newline='', encoding='utf-8') as output:
        csv.writer(output).writerows(rows)
    print(f'  {len(rows)} samples; host CPU {host_cpu:.2f}%; peak WS {observation["peak_working_set_mib"]} MiB', flush=True)
    return rows, {case: (value, digest) for case, _, value, digest in checks}


def summarize(directory, rows):
    groups = {}
    for variant, mode, case, count, sample, ns in rows:
        groups.setdefault((variant, mode, case, count), []).append((sample, ns / 1_000_000))
    with (directory / 'summary.csv').open('x', newline='', encoding='utf-8') as output:
        writer = csv.writer(output)
        writer.writerow(['variant', 'mode', 'case', 'strokes', 'n', 'median_ms', 'mean_ms',
                         'min_ms', 'max_ms', 'sample_sd_ms'])
        for key, samples in groups.items():
            assert sorted(index for index, _ in samples) == [1, 2, 3, 4, 5], key
            values = [value for _, value in samples]
            writer.writerow([*key, len(values), statistics.median(values), statistics.mean(values),
                             min(values), max(values), statistics.stdev(values)])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('--explore-500k', action='store_true')
    parser.add_argument('--repeat-small-controls', action='store_true')
    parser.add_argument('--cpu-ceiling', type=float, default=20.0)
    args = parser.parse_args()
    if not 0 < args.cpu_ceiling <= 100:
        parser.error('CPU ceiling must be in (0, 100]')
    if args.repeat_small_controls and args.explore_500k:
        parser.error('choose the small crossover or the full suite with the 500k exploration')
    directory = args.directory.resolve()
    with (directory / 'samples.csv').open('x', newline='', encoding='utf-8') as output:
        csv.writer(output).writerow(['variant', 'mode', 'case', 'strokes', 'sample', 'ns'])
    configuration = dict(memory_mib=available_memory(), logical_processors=os.cpu_count(),
                         initial_host_cpu_ceiling_pct=args.cpu_ceiling, probe_hashes={})
    for variant in ('baseline', 'candidate'):
        with (directory / f'{variant}.exe').open('rb') as binary:
            configuration['probe_hashes'][variant] = hashlib.file_digest(binary, 'sha256').hexdigest()
    (directory / 'host.json').write_text(json.dumps(configuration, indent=2), encoding='utf-8')
    rows = []
    schedule = [(1_000, ('baseline', 'candidate')),
                (10_000, ('candidate', 'baseline')),
                (100_000, ('baseline', 'candidate'))]
    if args.repeat_small_controls:
        schedule = [(count, order[::-1]) for count, order in schedule[:2]]
    for count, order in schedule:
        checks = []
        for variant in order:
            samples, control = run_probe(directory, variant, 'compare', count, args.cpu_ceiling)
            rows.extend(samples)
            checks.append(control)
        if checks[0] != checks[1] or set(checks[0]) != {'query', 'encoded'}:
            raise RuntimeError(f'Control digests differ at {count}: {checks}')
    if args.repeat_small_controls:
        summarize(directory, rows)
        return
    for count in (1_000, 10_000, 100_000):
        for mode in ('phases', 'render'):
            samples, _ = run_probe(directory, 'candidate', mode, count, args.cpu_ceiling)
            rows.extend(samples)
    if args.explore_500k and available_memory()[1] >= 4096:
        samples, _ = run_probe(directory, 'candidate', 'scale', 500_000, args.cpu_ceiling)
        rows.extend(samples)
    elif args.explore_500k:
        print('500,000 stroke exploration skipped: less than 4 GiB available', flush=True)
    summarize(directory, rows)


if __name__ == '__main__':
    main()
