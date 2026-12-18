"""Summarize the two fixed-size editing runs, retaining all measurements."""
import csv
import json
import re
import statistics as stat
import sys
from pathlib import Path

from viewport_report import percentile
from viewport import ROOT


def export(dest, variants):
    dest.mkdir(parents=True, exist_ok=True)
    traces = {}
    with (dest/'summary.csv').open('w', newline='') as summary, \
         (dest/'steps.csv').open('w', newline='') as raw, \
         (dest/'process.jsonl').open('w') as memory:
        steps = csv.writer(raw, lineterminator='\n')
        out = csv.writer(summary, lineterminator='\n')
        steps.writerow('variant n run step edit_and_settle_ns'.split())
        out.writerow(('variant n run steps jobs active_peak total_strokes median_ms mean_ms '
                      'p95_ms p99_ms max_ms window_rss_mib window_private_mib process_peak_mib').split())
        for label in variants:
            folder = ROOT/('sustain' if label == 'priority' else 'sustain-'+label)
            for n in [100000, 500000]:
                data = json.loads((folder/f'{n}.json').read_text())
                print(json.dumps(dict(id=f'{label}-{n}', **data), separators=(',', ':')), file=memory)
                samples = data['samples']
                peak = max(r[2] for r in samples)/2**20
                trace = {}
                traces[label, n] = trace
                offset = 0
                lines = re.findall(r'SOAK,([^\r\n]+)', (folder/f'{n}.log').read_text())
                assert len(lines) == 6
                for i, line in enumerate(lines):
                    run, count, jobs, active, strokes, values = line.split(',')
                    ns = list(map(int, values.split(';')))
                    assert len(ns) == int(count) and int(run) == i and int(strokes) == n+64
                    for j, duration in enumerate(ns):
                        steps.writerow([label, n, run, j, duration])
                        if i:
                            trace[offset+j] = duration / 1e6
                    offset += len(ns)
                    if not i:
                        continue
                    # Avoid startup, teardown and clock alignment uncertainty.
                    lo = 20 + (i-1)*30
                    window = [row for row in samples if lo <= row[0] < lo+15]
                    durations = [x/1e6 for x in ns]
                    metrics = [stat.median(durations), stat.mean(durations),
                               percentile(durations, .95), percentile(durations, .99), max(durations),
                               stat.median(r[1] for r in window)/2**20,
                               stat.median(r[3] for r in window)/2**20, peak]
                    out.writerow([label, n, run, count, jobs, active, strokes,
                                  *(round(x, 5) for x in metrics)])

    # A time-based warmup can end at different pan positions. Compare the
    # common absolute step range after all variants have finished warmup.
    with (dest/'matched.csv').open('w', newline='') as f:
        out = csv.writer(f, lineterminator='\n')
        out.writerow('variant n first last steps median_ms mean_ms p95_ms p99_ms'.split())
        for n in [100000, 500000]:
            shared = sorted(set.intersection(*(set(traces[v, n]) for v in variants)))
            assert shared and len(shared) == shared[-1] - shared[0] + 1
            for v in variants:
                values = [traces[v, n][i] for i in shared]
                summary = [stat.median(values), stat.mean(values),
                           percentile(values, .95), percentile(values, .99)]
                out.writerow([v, n, shared[0], shared[-1], len(shared),
                              *(round(x, 5) for x in summary)])


if __name__ == '__main__':
    export(Path(sys.argv[1]), sys.argv[2:])
