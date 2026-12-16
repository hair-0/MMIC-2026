"""Summarize automatic Xbox cycles without connecting to hardware."""
import argparse
import csv
import math
from collections import Counter
from pathlib import Path


def cycles(rows):
    current = None
    previous = None
    for row in rows:
        phase = row['phase']
        if phase == 'Prepare' and previous != 'Prepare':
            current = dict(result='incomplete', error=None, lateral=0., jitter=0.)
        if current is not None:
            current['jitter'] = max(current['jitter'], abs(float(row['period_ms']) - 1.))
            if phase not in ('Prepare', 'Manual', 'Fault', 'Stop'):
                current['lateral'] = max(current['lateral'], float(row['lateral_mm']))
            if phase in ('Fault', 'Stop', 'Manual'):
                if phase == 'Manual' and previous == 'Settling':
                    current['error'] = float(row['error_mm'])
                    current['result'] = ('success' if row['held'] == 'true'
                                         and current['error'] <= 0.1 and current['lateral'] <= 0.1
                                         else 'invalid completion')
                else:
                    current['result'] = row['reason'] or 'cancelled'
                yield current
                current = None
        previous = phase
    if current is not None:
        yield current


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('logs', nargs='+', type=Path)
    runs = []
    for path in parser.parse_args().logs:
        with path.open(encoding='utf-8', newline='') as stream:
            runs.extend(cycles(csv.DictReader(stream)))
        fault = path.with_suffix('.fault.txt')
        if fault.exists():
            print(path, fault.read_text(encoding='utf-8').strip())
    results = Counter(run['result'] for run in runs)
    n = len(runs)
    print(f"Cycles {n}, successful {results['success']}, rate {results['success']/max(n,1):.1%}")
    print(dict(results))
    for key, unit in [('error', 'mm'), ('lateral', 'mm'), ('jitter', 'ms')]:
        values = [r[key] for r in runs if r[key] is not None and math.isfinite(r[key])]
        if values:
            print(f'Max {key} {max(values):.6f} {unit}')
    if n < 30:
        print('Fewer than 30 cycles recorded.')


if __name__ == '__main__':
    main()
