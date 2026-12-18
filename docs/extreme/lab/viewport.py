"""Compile identical test probes in git archives, or sample already built executables."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import zipfile

ROOT = Path('_mesonbuild/phase3').resolve()
LAB = Path(__file__).resolve().parent


def build(label, ref):
    tree = ROOT / label
    tree.mkdir(parents=True)
    commit = subprocess.check_output(['git', 'rev-parse', '--verify', ref+'^{commit}'], text=True).strip()
    subprocess.run(['git', 'archive', '--format=zip', '-o', tree/'src.zip', commit], check=True)
    with zipfile.ZipFile(tree/'src.zip') as z:
        z.extractall(tree)
    store = tree/'crates/rnote-engine/src/store'
    shutil.copyfile(LAB/'viewport.rs', store/'viewport_lab.rs')
    if (store/'render_queue.rs').exists():
        shutil.copyfile(LAB/'policies.rs', store/'policies.rs')
        with (store/'viewport_lab.rs').open('a') as f:
            f.write('\n#[path="policies.rs"] mod policies;\n')
    with (store/'mod.rs').open('a') as f:
        f.write('\n#[cfg(test)]\nmod viewport_lab;\n')
    (tree/'revision').write_text(commit)
    command = ['cargo', 'test', '--release', '--locked', '--offline', '-p', 'rnote-engine',
               '--lib', '--no-run', '--manifest-path', tree/'Cargo.toml',
               '--message-format=json-render-diagnostics']
    result = subprocess.run(command, stdout=subprocess.PIPE, check=True)
    exe, = [msg['executable'] for msg in map(json.loads, result.stdout.splitlines())
            if msg.get('executable') and msg['target']['name'] == 'rnote_engine']
    shutil.copyfile(exe, ROOT/(label+'.exe'))


def sample(out, label, case, n):
    import time
    import psutil
    from sample import compiler_processes, available_memory
    path = out/f'{label}-{case}-{n}.log'
    if n >= 500000 and available_memory()[1] < 4096:
        raise RuntimeError('Less than 4 GiB available')
    for _ in range(60):
        cpu = psutil.cpu_percent(0.5)
        if cpu < 35 and not compiler_processes():
            break
    else:
        raise RuntimeError('Host busy')
    print(path.name, cpu, flush=True)
    start = time.perf_counter()
    memory = []
    compilers = set()
    with path.open('xb') as f:
        proc = psutil.Popen([ROOT/(label+'.exe'), 'store::viewport_lab::viewport_lab',
                             '--ignored', '--exact', '--nocapture', '--test-threads=1'],
                            env=dict(os.environ, CASE=case, COUNT=str(n)), stdout=f, stderr=subprocess.STDOUT)
        while proc.poll() is None:
            try:
                info = proc.memory_info()
                times = proc.cpu_times()
                memory.append((round(time.perf_counter()-start, 3), info.rss, info.peak_wset,
                               times.user + times.system))
            except psutil.NoSuchProcess:
                break
            compilers.update(compiler_processes())
            if time.perf_counter()-start > 240:
                proc.kill()
                raise TimeoutError(path)
            time.sleep(0.05)
        code = proc.wait()
    if code or compilers or '1 passed' not in path.read_text():
        raise RuntimeError((path, code, compilers))
    path.with_suffix('.json').write_text(json.dumps(dict(cpu_before=cpu, samples=memory,
        revision=(ROOT/label/'revision').read_text(), elapsed=time.perf_counter()-start)))


if __name__ == '__main__' and sys.argv[1] == 'build':
    build(*sys.argv[2:])


if __name__ == '__main__' and sys.argv[1] == 'run':
    output = ROOT/sys.argv[2]
    output.mkdir(exist_ok=True)
    scenarios = [('warm', n) for n in (1000, 10000, 100000, 500000)]
    scenarios += [('pan', n) for n in (1000, 10000, 100000, 500000)]
    scenarios += [('dense', 100000), ('overlap', 100000), ('zoom', 100000),
                  ('edit', 10000), ('pdf', 0), ('mixed', 10000)]
    for i, (case, n) in enumerate(scenarios):
        for label in sys.argv[3:][::(-1)**i]:
            if not (output/f'{label}-{case}-{n}.json').exists():
                sample(output, label, case, n)


if __name__ == '__main__' and sys.argv[1] == 'controls':
    from sample import compiler_processes, wait_for_idle
    output = ROOT/'crossover'
    output.mkdir(exist_ok=True)
    for case, n in [('dense', 100000), ('zoom', 100000), ('mixed', 10000),
                    ('pdf', 0), ('pan', 100000), ('edit', 10000)]:
        for label in ['after', 'before']:
            if not (output/f'{label}-{case}-{n}.json').exists():
                sample(output, label, case, n)
    idle = wait_for_idle(35)
    with (ROOT/'policies.log').open('xb') as f:
        proc = subprocess.run([ROOT/'after.exe', 'store::viewport_lab::policies::policies',
                               '--ignored', '--exact', '--nocapture', '--test-threads=1'],
                              stdout=f, stderr=subprocess.STDOUT, timeout=90)
    if proc.returncode or compiler_processes():
        raise RuntimeError('Policy controls failed')
    print('Policy control complete, CPU before launch', idle)
