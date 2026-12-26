"""Recheck Phase 4 sample coverage and key results without Windows or a rebuild."""

from collections import defaultdict
import csv
import json
import math
from pathlib import Path
from statistics import mean, median
import sys


def read(root, name):
    with (root / name).open(encoding="utf-8", newline="") as stream:
        yield from csv.DictReader(stream)


def describe(values):
    v = sorted(values)
    print(
        f"n={len(v)} mean={mean(v):.3f} median={median(v):.3f}",
        *(f"p{q}={v[math.ceil(len(v)*q/100)-1]:.3f}" for q in (90, 95, 99)),
        f"range={min(v):.3f}..{max(v):.3f}",
    )


def engine(root):
    rows = defaultdict(dict)
    hashes = defaultdict(set)
    for r in read(root, "edit.csv"):
        if r["group"] not in ("first", "million"):
            continue
        n, op, trial = int(r["n"]), r["op"], int(r["trial"])
        values = rows[n, op, r["label"]]
        assert trial not in values
        values[trial] = float(r["interaction"])
        if op in ("coldpen", "pen"):
            assert r["geometry"] and r["pixels"]
            hashes[n, op].add((r["geometry"], r["pixels"]))
    assert len(hashes) == 11 and all(len(s) == 1 for s in hashes.values())
    for n in (0, 1000, 10000, 100000, 500000, 1000000):
        labels = ["original", "new"]
        ops = ("cold", "coldpen", "pen", "cow")
        if n == 1000000:
            labels = ["new"]
            ops = ("cold", "pen", "pan", "zoom")
        elif n >= 100000:
            labels.append("text")
        for op in ops:
            for label in labels:
                values = rows[n, op, label]
                trials = 5 if n == 1000000 or label == "text" else 10
                assert set(values) == set(range(1, trials + 1)), (n, op, label)
                print(n, op, label, end=" ")
                describe(values.values())


def gtk(root):
    intervals = defaultdict(list)
    steps = defaultdict(list)
    inputs = defaultdict(list)
    for r in read(root, "gtk_frames.csv"):
        key = (int(r["n"]), r["label"], int(r["mode"]))
        steps[key, int(r["trial"])].append(int(r["step"]))
        if r["scene"] in ("pan", "pen", "zoom"):
            intervals[key, r["scene"]].append(float(r["interval_ms"]))
    for r in read(root, "monitor.csv"):
        if int(r["points"]):
            assert r["points"] == "4"
            inputs[int(r["n"]), int(r["trial"])].append(float(r["input_paint_ms"]))
    assert len(steps) == 30
    for n in (1000, 100000):
        for label, mode in (("old", 0), ("new", 0), ("new", 1)):
            key = (n, label, mode)
            for trial in range(1, 6):
                assert steps[key, trial] == list(range(480))
            for scene in ("pan", "pen", "zoom"):
                values = intervals[key, scene]
                assert len(values) == (400 if scene == "zoom" else 800)
                late = sum(x > 1000 / 60 for x in values)
                print(*key, scene, f"over60={late/len(values):.2%}", end=" ")
                describe(values)
        assert all(len(inputs[n, trial]) == 160 for trial in range(1, 6))
        print(n, "input to GTK after-paint", end=" ")
        describe(v for t in range(1, 6) for v in inputs[n, t])
    for label in ("old", "new"):
        states = json.loads((root / f"window-{label}.json").read_text())
        assert len(states) == 12
        for i, state in enumerate(states[:11]):
            assert state["maximized"] == bool(i % 2)
            if i % 2 == 0:
                assert state["rect"] == states[0]["rect"]


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run with Python assertions enabled")
    folder = (
        Path(sys.argv[1])
        if len(sys.argv) > 1
        else Path(__file__).parent / "results/2026-12-26"
    )
    engine(folder)
    gtk(folder)
