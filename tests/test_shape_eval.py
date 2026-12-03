"""scripts/shape-eval.py replays recorded Shape replies through the real binary and counts refusals."""
import json
from pathlib import Path
import sys
import tempfile
import test_launch as subprocess
import unittest

from shape_answer_terminal import BINARY, GOAL, SEED

ROOT = Path(__file__).resolve().parents[1]


def transcript(folder, stamp, reply):
    path = folder / f'pi-2026-12-03T18-{stamp}' / 'TEST.jsonl'
    path.parent.mkdir(parents=True)
    path.write_text('\n'.join(json.dumps(line) for line in [
        {'type': 'session'},
        {'type': 'message', 'message': {'role': 'user', 'content': [{'type': 'text', 'text': '{}'}]}},
        {'type': 'message', 'message': {'role': 'assistant', 'content': [{'type': 'text', 'text': reply}]}},
    ]) + '\n')


class ShapeEval(unittest.TestCase):
    def test_a_refused_and_an_accepted_reply_are_counted_once_each(self):
        with tempfile.TemporaryDirectory(prefix='tinkery-TEST-shape-eval-') as directory:
            root = Path(directory) / 'round'
            checkout = root / 'home/dev/TEST-repo'
            (checkout / 'src').mkdir(parents=True)
            (checkout / 'README.md').write_text('# TEST\n\nLocal only.\n')
            (checkout / 'src/main.rs').write_text('\n' * 11 + 'TEST refusal path\n')
            session = root / 'sessions/session-TEST'
            session.mkdir(parents=True)
            (session / 'ledger.json').write_text(json.dumps({'nodes': [
                {'id': 'goal', 'kind': 'decision', 'answer': GOAL},
                {'id': 'probe-real-sample', 'kind': 'decision', 'answer': 'TEST README.md:3 says local only.'},
                {'id': 'probe-pre-mortem', 'kind': 'decision', 'answer': 'skip'},
            ]}))
            transcript(session / 'transcripts', '01', 'TEST not a reply')
            transcript(session / 'transcripts', '02', json.dumps(SEED))
            before = sorted(p.relative_to(root) for p in root.rglob('*'))
            output = Path(directory) / 'report'
            result = subprocess.run(
                [sys.executable, '-I', str(ROOT / 'scripts/shape-eval.py'), '--binary', str(BINARY),
                 '--output', str(output), str(root)],
                env=subprocess.environment(), capture_output=True, text=True, timeout=300)
            self.assertEqual(result.returncode, 0, result.stderr)
            summary = json.loads((output / 'report.json').read_text())['summary']
            self.assertEqual((summary['replies_replayed'], summary['accepted'], summary['refused']), (2, 1, 1), summary)
            self.assertEqual(summary['diverged'], 0, summary)
            self.assertEqual(list(summary['refusals_by_rule']), ['The reply contains no JSON object'], summary)
            self.assertEqual(sorted(p.relative_to(root) for p in root.rglob('*')), before, 'The replay wrote into the round')
            again = subprocess.run(
                [sys.executable, '-I', str(ROOT / 'scripts/shape-eval.py'), '--binary', str(BINARY),
                 '--output', str(output), str(root)],
                env=subprocess.environment(), capture_output=True, text=True, timeout=60)
            self.assertNotEqual(again.returncode, 0)
            self.assertIn('exists', again.stderr)


if __name__ == '__main__':
    unittest.main()
