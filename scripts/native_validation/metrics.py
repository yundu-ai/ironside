"""Analyze normalized system traces without treating GPU submit as presentation."""
import argparse
import json
import math
import statistics
from pathlib import Path


def valid(x):
    return type(x) in (float, int) and math.isfinite(x) and x >= 0


def measured(trace, event, *fields):
    return (bool(trace.get('clock')) and event.get('clock') == trace['clock']
            and valid(event.get('start_ms'))
            and all(valid(event.get(k)) and event[k] >= event['start_ms'] for k in fields))


def analyze(trace):
    values = {key: trace.get(key) for key in (
        'peak_bytes', 'installed_bytes', 'idle_frames', 'idle_ms', 'resume_ms')}
    missing = [k for k, v in values.items() if not valid(v)]
    if not trace.get('configuration'):
        missing.append('configuration')
    if values['idle_ms'] == 0:
        missing.append('idle_ms')
    launches = {'cold': [], 'warm': []}
    for event in trace.get('launches', []):
        cache = event.get('cache')
        if cache not in launches or not measured(trace, event, 'interactive_ms'):
            missing.append('launch timing')
            continue
        launches[cache].append(event['interactive_ms'] - event['start_ms'])
    for cache, times in launches.items():
        if times:
            values[cache + '_median_ms'] = statistics.median(times)
        else:
            missing.append(cache)
    frames = trace.get('frames', [])
    n = len(frames)
    if n and all(measured(trace, f, 'present_ms', 'deadline_ms') for f in frames):
        durations = sorted(f['present_ms'] - f['start_ms'] for f in frames)
        late = sum(f['present_ms'] > f['deadline_ms'] for f in frames)
        values.update(late_count=late, late_fraction=late / n, max_ms=max(durations))
        for p in (50, 95, 99):
            values[f'p{p}_ms'] = durations[math.ceil(n * p / 100) - 1]
    else:
        missing.append('frame timing')

    failed = []
    budgets = trace.get('budgets', {})
    required = trace.get('required', [])
    if not required:
        missing.append('required budgets')
    for key in required:
        rule = budgets.get(key, {})
        direction = rule.get('direction')
        if (not valid(values.get(key)) or not rule.get('baseline')
                or direction not in ('min', 'max') or not valid(rule.get('limit'))
                or not valid(rule.get('tolerance'))):
            missing.append('budget ' + key)
            continue
        excess = values[key] - rule['limit']
        if (excess if direction == 'max' else -excess) > rule['tolerance']:
            failed.append(key)
    status = 'fail' if failed else 'pending' if missing else 'pass'
    return dict(status=status, configuration=trace.get('configuration'), metrics=values,
                launches_ms=launches, frame_count=n, algorithm='nearest-rank',
                missing=sorted(set(missing)), failed=failed, budgets=budgets)


def compare(a, b):
    reports = [analyze(t) for t in (a, b)]
    reasons = []
    if a.get('framework') != 'Ironside' or b.get('framework') not in ('Slint', 'Flutter'):
        reasons.append('framework')
    fields = ('device', 'data', 'font', 'row_height', 'viewport', 'hz', 'temperature', 'cache_policy')
    conditions = a.get('conditions', {})
    if conditions != b.get('conditions') or not all(conditions.get(k) for k in fields):
        reasons.append('conditions')
    if a.get('configuration') != b.get('configuration'):
        reasons.append('configuration')
    for t, report in zip((a, b), reports):
        report.update({k: t.get(k) for k in ('framework', 'version', 'optimization', 'conditions', 'order')})
        if not t.get('version') or t.get('optimization') != 'release':
            reasons.append('build')
        if any(not m.startswith(('budget ', 'required budgets')) for m in report['missing']):
            reasons.append('incomplete trace')
        unique = {(f.get('run_id'), f.get('start_ms')) for f in t.get('frames', [])}
        if len(unique) < 1000 or len(unique) != report['frame_count']:
            reasons.append('frames')
        launches = t.get('launches', [])
        ids = {e.get('run_id') for e in launches}
        if None in ids or len(ids) != len(launches) or min(map(len, report['launches_ms'].values())) < 10:
            reasons.append('launches')
    order = a.get('order', [])
    if (len(order) != len(a.get('launches', [])) or set(order) != {1, 2}
            or b.get('order') != [3 - x for x in order]
            or [e.get('cache') for e in a.get('launches', [])] !=
               [e.get('cache') for e in b.get('launches', [])]):
        reasons.append('rotation')
    return dict(comparable=not reasons, reasons=sorted(set(reasons)), reports=reports)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('trace', type=Path)
    parser.add_argument('--compare', type=Path)
    args = parser.parse_args()
    try:
        first = json.loads(args.trace.read_text())
        result = compare(first, json.loads(args.compare.read_text())) if args.compare else analyze(first)
        print(json.dumps(result, ensure_ascii=False, allow_nan=False, indent=2))
    except (OSError, ValueError, TypeError, AttributeError, OverflowError) as exc:
        parser.error(str(exc))
