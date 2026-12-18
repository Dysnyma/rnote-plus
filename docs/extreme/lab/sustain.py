"""Run the bounded editing trace, then counterbalance page priorities."""
import json
import os
import re
import subprocess
import time
import sys

import psutil
from sample import available_memory, compiler_processes, wait_for_idle
from viewport import ROOT, sample


def soak(out, count, label):
    dest = out/str(count)
    if dest.with_suffix('.json').exists():
        return
    cpu = wait_for_idle(35)
    if available_memory()[1] < 4096:
        raise RuntimeError('Less than 4 GiB available')
    print('Starting', count, cpu, flush=True)
    samples = []
    compilers = set()
    start = time.perf_counter()
    with dest.with_suffix('.log').open('xb') as log:
        proc = psutil.Popen([ROOT/(label+'.exe'), 'store::viewport_lab::policies::soak',
                             '--ignored', '--exact', '--nocapture', '--test-threads=1'],
                            env=dict(os.environ, COUNT=str(count)), stdout=log, stderr=subprocess.STDOUT)
        while proc.poll() is None:
            try:
                info = proc.memory_info()
                times = proc.cpu_times()
                elapsed = time.perf_counter()-start
                samples.append([round(elapsed, 3), info.rss, info.peak_wset, info.private,
                                times.user + times.system])
            except psutil.NoSuchProcess:
                break
            if elapsed > 240:
                proc.kill()
                raise TimeoutError(dest)
            compilers.update(compiler_processes())
            time.sleep(0.5)
    rows = re.findall(r'SOAK,([^\r\n]+)', dest.with_suffix('.log').read_text())
    if proc.wait() or compilers or len(rows) != 6:
        raise RuntimeError((dest, compilers))
    dest.with_suffix('.json').write_text(json.dumps(dict(cpu_before=cpu, samples=samples,
        revision=(ROOT/label/'revision').read_text(), elapsed=time.perf_counter()-start)))
    print('Completed', count, flush=True)


if __name__ == '__main__':
    label = sys.argv[1]
    out = ROOT/('sustain' if label == 'priority' else 'sustain-'+label)
    out.mkdir(exist_ok=True)
    for n in [500000, 100000]:
        soak(out, n, label)
    if label != 'priority':
        sys.exit(0)
    check = ROOT/'pages'
    check.mkdir(exist_ok=True)
    for case, n in [('mixed', 10000), ('pdf', 0)]:
        for label in ['priority', 'after', 'before']:
            if not (check/f'{label}-{case}-{n}.json').exists():
                sample(check, label, case, n)
