"""No wrapped row of a Think dump starts with a space, in the editor or in the source pane."""
import re
from pathlib import Path
import tempfile

from think_history_terminal import MENU, Terminal

STUB = '''#!/usr/bin/env python3
import json, sys
request = json.load(sys.stdin)
_print = print
def print(text='', *args, **kwargs):  # TEST: who and why quote the words, as a live reply must
    try:
        value = json.loads(text)
    except (TypeError, ValueError):
        value = None
    if isinstance(value, dict) and 'parts' in value and 'quotes' not in value:
        words = request['sources'][0]['text'].strip()[:40]
        value['quotes'] = dict(who=words, why=words)
        text = json.dumps(value)
    _print(text, *args, **kwargs)
if request.get('kind') == 'decision-review':
    reply = {'decisions': []}
else:
    reply = {'parts': {'who': 'I', 'outcome': 'Rows keep their left edge',
             'why': 'a stray space reads as an indent', 'done_when': 'every row starts at the margin'},
             'questions': []}
print(json.dumps(reply))
'''
# One-letter words fill a row exactly at odd widths; the leading "yy" does so at even widths.
DUMP = 'x ' * 70 + 'end\n' + 'yy' + ' x' * 70 + ' end'


def dump_rows(frame):
    """Return the left margin of each row that begins with dump words."""
    return [len(match.group(1)) for line in frame.splitlines()
            if (match := re.match(r'^( *)(?:x|yy)(?: x)+ *(?:end)?(?:   |$)', line))]


def journey(width, height):
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-think-wrap-') as directory:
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
            typed = terminal.send(b'\x1b[200~' + DUMP.encode() + b'\x1b[201~', 'yy x')
            terminal.send(b'\x1bOQ', '1  Clarify into a goal')
            read = terminal.send(b'1', 'Ready for your review')
            for name, frame in (('editor', typed), ('source pane', read)):
                margins = dump_rows(frame)
                assert len(margins) >= 3 and len(set(margins)) == 1, (width, name, margins, frame)
        finally:
            terminal.close()


if __name__ == '__main__':
    for size in ((80, 24), (100, 30), (101, 30)):
        journey(*size)
