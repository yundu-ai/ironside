import unittest

from metrics import analyze


def trace():
    return {
        'configuration': 'test-phone',
        'clock': 'monotonic',
        'launches': [
            {'cache': cache, 'start_ms': t, 'interactive_ms': t + 200, 'clock': 'monotonic'}
            for t, cache in enumerate(('cold', 'warm'))
        ],
        'frames': [
            {'start_ms': 0, 'deadline_ms': 8, 'present_ms': 8, 'clock': 'monotonic'},
            {'start_ms': 8, 'deadline_ms': 24, 'present_ms': 25, 'clock': 'monotonic'},
        ],
        'peak_bytes': 125, 'installed_bytes': 200, 'idle_frames': 0,
        'idle_ms': 5000, 'resume_ms': 20,
        'required': ['p99_ms'],
        'budgets': {'p99_ms': {'direction': 'max', 'limit': 16, 'tolerance': 1, 'baseline': 'v1'}},
    }


class MetricsTest(unittest.TestCase):
    def test_actual_deadlines_and_inclusive_budget(self):
        report = analyze(trace())
        self.assertEqual(report['status'], 'pass')
        self.assertEqual(report['metrics']['late_fraction'], .5)
        self.assertEqual(report['metrics']['p99_ms'], 17)
        self.assertEqual(report['metrics']['cold_median_ms'], 200)

    def test_unobserved_is_pending(self):
        for key in ('present_ms', 'clock', 'deadline_ms'):
            sample = trace()
            del sample['frames'][0][key]
            self.assertEqual(analyze(sample)['status'], 'pending')
        for key in ('budgets', 'frames', 'required', 'idle_frames', 'launches'):
            sample = trace()
            del sample[key]
            self.assertEqual(analyze(sample)['status'], 'pending')
        sample = trace()
        sample['launches'][0]['clock'] = 'unknown'
        self.assertEqual(analyze(sample)['status'], 'pending')

    def test_exceeded_and_direction(self):
        sample = trace()
        limit = sample['budgets']['p99_ms']
        limit['tolerance'] = 0
        self.assertEqual(analyze(sample)['failed'], ['p99_ms'])
        limit['direction'] = 'min'
        self.assertEqual(analyze(sample)['status'], 'pass')
        del limit['baseline']
        self.assertEqual(analyze(sample)['status'], 'pending')

    def test_matched_runs_and_rejected_comparisons(self):
        from metrics import compare
        for framework in ('Flutter', 'Slint'):
            a, b = trace(), trace()
            for item, name in ((a, 'Ironside'), (b, framework)):
                item.update(framework=name, version='v1', optimization='release',
                            conditions=dict(device='same', data='A', font='F', row_height=32,
                                            viewport='400x800', hz=60, temperature='20-25',
                                            cache_policy='reset'))
                item['launches'] = [dict(e, run_id=i) for i, e in enumerate(item['launches'] * 10)]
                item['frames'] = [dict(e, start_ms=i*20, deadline_ms=i*20+16, present_ms=i*20+17)
                                  for i, e in enumerate(item['frames'] * 500)]
                item['order'] = [1, 2] * 10 if name == 'Ironside' else [2, 1] * 10
            self.assertTrue(compare(a, b)['comparable'])
            b["optimization"] = "debug"
            self.assertFalse(compare(a, b)["comparable"])
            b["optimization"] = "release"
            last = b['frames'].pop()
            self.assertFalse(compare(a, b)['comparable'])
            b['frames'].append(last)
            b['conditions']['hz'] = 120
            self.assertFalse(compare(a, b)['comparable'])
