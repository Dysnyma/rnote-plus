"""Validate the paired traces and export every timing, count and process sample."""
import csv
import json
import math
from pathlib import Path
import re
import statistics as stat
import sys


def percentile(values, p):
    return sorted(values)[math.ceil(p * len(values)) - 1]


def export(source, destination):
    destination.mkdir(parents=True, exist_ok=True)
    controls = {}
    variants = {}
    with (destination/'samples.csv').open('w', newline='') as raw, \
         (destination/'observations.jsonl').open('w') as process, \
         (destination/'summary.csv').open('w', newline='') as summary:
        out = csv.writer(raw, lineterminator='\n')
        report = csv.writer(summary, lineterminator='\n')
        out.writerow('variant case n run step query_ns dispatch_ns settled_ns candidates jobs ordered_digest'.split())
        fields = 'variant case n steps candidates_mean jobs hit_pct peak_ws_mib last_ws_mib cpu_s wall_s'
        clocks = ['query', 'dispatch', 'settled']
        report.writerow(fields.split()+[f'{clock}_{metric}_ms' for clock in clocks
                                        for metric in ['mean', 'median', 'min', 'max', 'p95', 'p99']])
        for path in sorted(source.glob('*.json')):
            label, case, n = path.stem.split('-')
            data = json.loads(path.read_text())
            print(json.dumps(dict(id=path.stem, **data), separators=(',', ':')), file=process)
            lines = re.findall(r'ROW,([^\r\n]+)', path.with_suffix('.log').read_text())
            rows = [row.split(',') for row in lines]
            steps = {'edit': 200, 'pan': 32, 'zoom': 12, 'pdf': 10, 'mixed': 10}.get(case, 4)
            assert [(int(r[0]), int(r[1])) for r in rows] == [
                (i, j) for i in range(1, 6) for j in range(steps)], path
            expected = [(r[5], r[6], r[7]) for r in rows]
            assert controls.setdefault((case, n), expected) == expected, path
            variants.setdefault(label, set()).add((case, n))
            for row in rows:
                out.writerow([label, case, n, *row])
            hits, jobs = [sum(int(r[i]) for r in rows) for i in (5, 6)]
            samples = data['samples']
            peak = max(s[2] for s in samples)/2**20
            tail = samples[-1][1]/2**20
            line = [label, case, n, len(rows), hits/len(rows), jobs, 100*(1-jobs/hits),
                    peak, tail, samples[-1][3], data['elapsed']]
            for i in (2, 3, 4):
                values = [int(r[i])/1e6 for r in rows]
                line += [stat.mean(values), stat.median(values), min(values), max(values),
                         percentile(values, .95), percentile(values, .99)]
            report.writerow([round(v, 6) if isinstance(v, float) else v for v in line])
    assert len(variants) >= 2 and all(v == set(controls) for v in variants.values())
    print('Matched', sum(map(len, controls.values())), 'steps per variant in', len(controls), 'cases')


def export_policies(source, destination):
    rows = re.findall(r'(?:POLICY|HALO),[^\r\n]+', source.read_text())
    assert len(rows) == 30
    destination.parent.mkdir(parents=True, exist_ok=True)
    with destination.open('w', newline='') as output:
        out = csv.writer(output, lineterminator='\n')
        out.writerow('experiment run factor jobs_or_queries active_peak image_bytes total_ns'.split())
        for line in rows:
            row = line.split(',')
            if row[0] == 'HALO':
                row[4:4] = ['', '']
            assert len(row) == 7
            out.writerow(row)


if __name__ == '__main__':
    source, destination = map(Path, sys.argv[1:])
    if source.is_file():
        export_policies(source, destination)
    else:
        export(source, destination)
