"""Export raw probe and process data. Run after all test processes have exited."""

from collections import defaultdict
import csv
import json
import math
from pathlib import Path
from statistics import median, mean
import sys
from latency import ROOT


def quantile(seq, p):
    return sorted(seq)[math.ceil(p * len(seq)) - 1]


def engine(folder, src):
    columns = "index op n setup first initial_jobs prep action a b c d history dispatch settle jobs active end close bytes pixels geometry".split()
    groups = defaultdict(list)
    signatures = defaultdict(set)
    with (folder / "edit.csv").open("w", newline="") as f, (
        folder / "process.jsonl"
    ).open("w") as out:
        raw = csv.writer(f, lineterminator="\n")
        raw.writerow(
            [
                "group",
                "label",
                "trial",
                "trace",
                *columns,
                "interaction",
                "peak_rss",
                "max_private",
                "wall_s",
            ]
        )
        for tag in src:
            for path in sorted((ROOT / tag).glob("*.json")):
                d = json.loads(path.read_text())
                print(json.dumps({"group": tag, **d}, separators=(",", ":")), file=out)
                if d["trace"] == "init" or d["label"] == "resources":
                    continue
                label, trace = d["label"], d["trace"]
                for i, line in enumerate(d["rows"]):
                    name, *fields = line.split(",")
                    fields += [""] * (len(columns) - len(fields))
                    assert name == "EDIT" and len(columns) == len(fields)
                    item = dict(zip(columns, fields))
                    op = item["op"]
                    assert i == int(item["index"]) and trace.split("+")[i] == op
                    for key in columns[3:-2]:
                        item[key] = float(item[key]) if item[key] else 0
                    item["interaction"] = sum(
                        item[k] for k in ("action", "history", "dispatch", "settle")
                    )
                    item["peak_rss"] = max(r[2] for r in d["mem"]) / 2**20
                    item["max_private"] = max(r[3] for r in d["mem"]) / 2**20
                    item["wall_s"] = d["elapsed"]
                    raw.writerow(
                        [
                            tag,
                            label,
                            d["trial"],
                            trace,
                            *fields,
                            *[
                                round(item[k], 6)
                                for k in (
                                    "interaction",
                                    "peak_rss",
                                    "max_private",
                                    "wall_s",
                                )
                            ],
                        ]
                    )
                    groups[tag, trace, op, d["n"], label].append(item)
                    if item["geometry"] and op in ("pen", "coldpen"):
                        signatures[tag, trace, op, d["n"]].add(
                            (item["geometry"], item["pixels"])
                        )
    with (folder / "engine.csv").open("w", newline="") as f:
        table = csv.writer(f, lineterminator="\n")
        table.writerow(
            "group trace op n label runs metric median mean min max p95 p99".split()
        )
        for group, rows in sorted(groups.items()):
            for key in [
                *columns[3:-2],
                "interaction",
                "peak_rss",
                "max_private",
                "wall_s",
            ]:
                vals = [r[key] for r in rows]
                table.writerow(
                    [
                        *group,
                        len(vals),
                        key,
                        *[
                            round(v, 5)
                            for v in (
                                median(vals),
                                mean(vals),
                                min(vals),
                                max(vals),
                                quantile(vals, 0.95),
                                quantile(vals, 0.99),
                            )
                        ],
                    ]
                )
    if "resdata" in src:
        with (folder / "memory.csv").open("w", newline="") as f:
            table = csv.writer(f, lineterminator="\n")
            table.writerow(
                "mode n trial phase index_or_jobs total active image_bytes elapsed_ns rss private peak_rss".split()
            )
            for path in sorted((ROOT / "resdata").glob("resources-*.json")):
                d = json.loads(path.read_text())
                for line in d["rows"]:
                    table.writerow(
                        [d["trace"], d["n"], d["trial"], *line.split(",")[1:]]
                    )
    print(
        "Engine groups",
        len(groups),
        "geometry/pixel pairs",
        len(signatures),
        "differences",
        [(k, len(s)) for k, s in signatures.items() if len(s) > 1],
    )


def gui(folder, src):
    groups = defaultdict(list)
    with (folder / "gtk_frames.csv").open("w", newline="") as f, (
        folder / "gtk_process.jsonl"
    ).open("w") as out, (folder / "monitor.csv").open("w", newline="") as mf:
        raw = csv.writer(f, lineterminator="\n")
        monitor = csv.writer(mf, lineterminator="\n")
        first = True
        raw.writerow(
            "group label n mode trial scene frame step elapsed_ms work_ms tick_paint_ms points offset_x offset_y interval_ms".split()
        )
        for tag in src:
            for path in sorted((ROOT / tag).glob("*/results.json")):
                label, n, mode, trial = path.parent.name.split("-")
                d = json.loads(path.read_text())
                print(
                    json.dumps(
                        dict(group=tag, label=label, **d), separators=(",", ":")
                    ),
                    file=out,
                )
                prefix = [tag, label, n, mode, trial]
                if int(mode):
                    with (path.parent / "monitor.csv").open() as mf_in:
                        it = csv.reader(mf_in)
                        header = next(it)
                        if first:
                            monitor.writerow(
                                ["group", "label", "n", "mode", "trial", *header]
                            )
                            first = False
                        for r in it:
                            assert len(r) == len(header)
                            monitor.writerow([*prefix, *r])
                rows = list(csv.DictReader((path.parent / "frames.csv").open()))
                assert len(rows) == 480
                previous = 0
                for j, row in enumerate(rows):
                    assert int(row["step"]) == j
                    at = float(row["elapsed_ms"])
                    dt = at - previous
                    previous = at
                    scene = next(
                        s
                        for hi, s in [
                            (40, "warm"),
                            (200, "pan"),
                            (360, "pen"),
                            (440, "zoom"),
                            (480, "tail"),
                        ]
                        if j < hi
                    )
                    raw.writerow(
                        [*prefix, scene, *row.values(), round(dt, 6) if j else ""]
                    )
                    if scene not in ("warm", "tail"):
                        groups[tag, label, n, mode, scene, trial].append(
                            (dt, float(row["work_ms"]), float(row["tick_paint_ms"]))
                        )
    with (folder / "gtk_summary.csv").open("w", newline="") as f:
        table = csv.writer(f, lineterminator="\n")
        table.writerow(
            "group label n mode scene trial frames metric mean median p90 p95 p99 max over60_pct over120_pct over144_pct consecutive60 fps".split()
        )
        for group, rows in sorted(groups.items()):
            for i, name in enumerate(["interval", "work", "tick_paint"]):
                seq = [r[i] for r in rows]
                stats = [
                    mean(seq),
                    median(seq),
                    quantile(seq, 0.9),
                    quantile(seq, 0.95),
                    quantile(seq, 0.99),
                    max(seq),
                ]
                if i == 0:
                    stats += [
                        100 * sum(x > 1000 / hz for x in seq) / len(seq)
                        for hz in (60, 120, 144)
                    ]
                    late = [x > 1000 / 60 for x in seq]
                    # Runs of at least two consecutive over-budget frames within this scene.
                    stats += [
                        sum(
                            a and b and (j == 0 or not late[j - 1])
                            for j, (a, b) in enumerate(zip(late, late[1:]))
                        ),
                        1000 / mean(seq),
                    ]
                table.writerow(
                    [
                        *group,
                        len(rows),
                        name,
                        *[round(v, 6) for v in stats],
                        *([""] * (11 - len(stats))),
                    ]
                )
    for path in sorted((ROOT / "window").glob("*/results.json")):
        label = path.parent.name.split("-")[0]
        sample = json.loads(path.read_text())["window"]
        (folder / f"window-{label}.json").write_text(
            json.dumps(sample, indent=2) + "\n", newline="\n"
        )
    print("GUI groups", len(groups))


if __name__ == "__main__":
    folder = Path(sys.argv[2])
    folder.mkdir(exist_ok=True, parents=True)
    {"engine": engine, "gui": gui}[sys.argv[1]](folder, sys.argv[3:])
