"""A Think reply that wraps its board in a code fence and adds prose after it is still read."""
from pathlib import Path
import tempfile

from think_history_terminal import MENU, Terminal

STUB = '''#!/usr/bin/env python3
import json, sys
request = json.load(sys.stdin)
if request.get('kind') == 'decision-review':
    print(json.dumps({'decisions': []}))
else:
    board = {'parts': {'who': 'I', 'outcome': 'Fenced boards are read',
             'why': 'a summary after the board is not the board', 'done_when': 'the reading shows'},
             'questions': []}
    print('```json\\n' + json.dumps(board, indent=2) + '\\n```\\n\\n- **Goal:** fenced boards.\\n\\nWhat should I keep?')
'''


def journey(width, height):
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-think-fence-') as directory:
        root = Path(directory).resolve()
        host = root / 'stub-pi'
        host.write_text(STUB)
        host.chmod(0o700)
        terminal = Terminal(root, width, height, ['--operator', 'agent', '--home', '--shape-pi',
            '--shape-budget', '2', '--model', 'test/model', '--pi-command', host,
            '--record-root', root / 'TEST-records', '--seed-session-root', root / 'TEST-sessions'],
            home=root / 'TEST-home')
        try:
            terminal.wait(lambda frame: MENU in frame)
            terminal.send(b'1', "What's on your mind?")
            terminal.send(b'\x1b[200~A reply in a code fence must still read.\x1b[201~', 'code fence')
            terminal.send(b'\x1bOQ', '1  Clarify into a goal')
            read = terminal.send(b'1', 'Ready for your review')
            assert 'Fenced boards are read' in read and 'Reading failed' not in read, read
        finally:
            terminal.close()


if __name__ == '__main__':
    for size in ((80, 24), (100, 30)):
        journey(*size)
