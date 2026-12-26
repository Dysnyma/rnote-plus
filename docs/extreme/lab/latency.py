"""Build one archived Release engine at a time. No checkout or user files."""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
import zipfile

import psutil

LAB = Path(__file__).resolve().parent
ROOT = Path("_mesonbuild/phase4").resolve()
ROOT.mkdir(parents=True, exist_ok=True)


def build(label, rev):
    tree = ROOT / label
    tree.mkdir(exist_ok=True)
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", rev + "^{commit}"], text=True
    ).strip()
    subprocess.run(
        ["git", "archive", "--format=zip", "-o", tree / "src.zip", commit], check=True
    )
    with zipfile.ZipFile(tree / "src.zip") as z:
        z.extractall(tree)
    store = tree / "crates/rnote-engine/src/store"
    shutil.copyfile(LAB / "viewport.rs", store / "viewport_lab.rs")
    shutil.copyfile(LAB / "first_edit.rs", store / "first_edit.rs")
    with (store / "viewport_lab.rs").open("a") as f:
        f.write('\n#[path="first_edit.rs"] mod latency;\n')
    if label == "resources":
        shutil.copyfile(LAB / "lifetime.rs", store / "lifetime.rs")
        with (store / "viewport_lab.rs").open("a") as f:
            f.write('\n#[path="lifetime.rs"] mod memory;\n')
    with (store / "mod.rs").open("a") as f:
        f.write("\n#[cfg(test)] mod viewport_lab;\n")
    (tree / "revision").write_text(commit)
    env = dict(
        os.environ,
        CARGO_PROFILE_RELEASE_LTO="off",
        CARGO_PROFILE_RELEASE_DEBUG="0",
        CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16",
        CARGO_TARGET_DIR=str(ROOT / "target"),
    )
    r = subprocess.run(
        [
            "cargo",
            "test",
            "--release",
            "--offline",
            "--locked",
            "--manifest-path",
            tree / "Cargo.toml",
            "-p",
            "rnote-engine",
            "--lib",
            "--no-run",
            "--message-format=json-render-diagnostics",
        ],
        env=env,
        stdout=subprocess.PIPE,
        check=True,
    )
    (exe,) = [
        msg["executable"]
        for msg in map(json.loads, r.stdout.splitlines())
        if msg.get("executable") and msg["target"]["name"] == "rnote_engine"
    ]
    shutil.copyfile(exe, ROOT / (label + ".exe"))


def sample(folder, label, n, trace, trial):
    path = folder / f"{label}-{n}-{trace}-{trial}.json"
    if path.exists():
        return
    limit = (
        1400
        if n < 100000
        else (3100 if n == 100000 else (4500 if n <= 500000 else 6500))
    )
    for _ in range(90):
        cpu = psutil.cpu_percent(0.5)
        if psutil.virtual_memory().available > limit * 2**20 and cpu < 45:
            break
    else:
        raise RuntimeError("Load or memory guard " + str(path))
    print(path.name, cpu, flush=True)
    t = time.perf_counter()
    mem = []
    with path.with_suffix(".log").open("wb") as out:
        proc = psutil.Popen(
            [
                ROOT / (label + ".exe"),
                (
                    "store::viewport_lab::memory::lifetime"
                    if label == "resources"
                    else "store::viewport_lab::latency::first_edit"
                ),
                "--ignored",
                "--exact",
                "--test-threads=1",
                "--nocapture",
            ],
            stdout=out,
            stderr=subprocess.STDOUT,
            env=dict(os.environ, COUNT=str(n), TRACE=trace),
        )
        while proc.poll() is None:
            try:
                m = proc.memory_info()
                c = proc.cpu_times()
                mem.append(
                    [
                        round(time.perf_counter() - t, 4),
                        m.rss,
                        m.peak_wset,
                        m.private,
                        c.user + c.system,
                    ]
                )
            except psutil.NoSuchProcess:
                break
            if (
                time.perf_counter() - t > 240
                or psutil.virtual_memory().available < 900 * 2**20
            ):
                proc.kill()
                raise RuntimeError("Time or memory guard " + str(path))
            time.sleep(0.05)
    log = path.with_suffix(".log").read_text()
    if proc.wait() or "1 passed" not in log:
        raise RuntimeError(log[-750:])
    rows = re.findall(r"(?:INIT|EDIT|MEM),[^\r\n]+", log)
    if label == "resources":
        assert rows and rows[-1].startswith("MEM,close,")
    else:
        assert len(rows) == (2 if trace == "init" else len(trace.split("+")))
    path.write_text(
        json.dumps(
            dict(
                label=label,
                rev=(ROOT / label / "revision").read_text(),
                n=n,
                trace=trace,
                trial=trial,
                elapsed=time.perf_counter() - t,
                rows=rows,
                cpu=cpu,
                mem=mem,
            )
        )
    )


if __name__ == "__main__":
    if sys.argv[1] == "build":
        build(*sys.argv[2:])
    elif sys.argv[1] == "run":
        folder = ROOT / sys.argv[2]
        folder.mkdir(exist_ok=True)
        for trial in range(1, int(sys.argv[3]) + 1):
            for n in map(int, sys.argv[4].split(",")):
                for label in sys.argv[6:][:: (-1) ** trial]:
                    sample(folder, label, n, sys.argv[5], trial)
