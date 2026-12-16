import unittest
from analyze_log import cycles


class LogTests(unittest.TestCase):
    def test_completion_and_missing_data(self):
        def frame(phase):
            return dict(phase=phase, held='true', period_ms='1.02', lateral_mm='0.03',
                        error_mm='0.08', reason='')

        rows = [frame(p) for p in ('Manual', 'Prepare', 'Advance', 'Verify',
                                   'Return', 'Settling', 'Manual', 'Prepare', 'Fault',
                                   'Prepare', 'Advance')]
        rows[8]['reason'] = 'controller lost'
        runs = list(cycles(rows))
        self.assertEqual([r['result'] for r in runs], ['success', 'controller lost', 'incomplete'])
        self.assertAlmostEqual(runs[0]['jitter'], 0.02)
        rows[6]['held'] = 'false'
        self.assertEqual(next(cycles(rows))['result'], 'invalid completion')
