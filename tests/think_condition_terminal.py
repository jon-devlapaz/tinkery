"""Think keeps the operator's condition in the goal and each sentence of why whole;
fake Pi, temporary TEST roots, no providers."""
import json
import re
from pathlib import Path
import tempfile

from think_history_terminal import Terminal
from shape_answer_terminal import make as make_session

HOST = '''#!/usr/bin/env python3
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
    print('{"decisions":[]}')
else:
    print(json.dumps(dict(parts=dict(who='I', outcome=OUTCOME, when='at work',
        why=WHY, done_when='TEST done'),
        open=['why'], questions=[dict(id='reason', target='why', text='Which TEST reason?')])))
'''


def journey(outcome, goal, why='TEST reason', shown=None):
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-condition-') as directory:
        root = Path(directory)
        host = root / 'TEST-pi'
        host.write_text(HOST.replace('OUTCOME', json.dumps(outcome)).replace('WHY', json.dumps(why)))
        host.chmod(0o700)
        sessions = root / 'TEST-sessions'
        make_session(sessions)
        terminal = Terminal(root, 100, 30, [
            '--operator', 'agent', '--shape-pi', '--model', 'test/condition', '--pi-command', host,
            '--shape-budget', '1', '--seed-session-root', sessions, '--record-root', root / 'TEST-records'])
        try:
            terminal.wait(lambda screen: "What's on your mind?" in screen)
            terminal.send(b'TEST thermostat words', 'TEST thermostat words')
            terminal.send(b'\x1bOQ', '1  Clarify into a goal')
            screen = terminal.send(b'1', 'Which TEST reason?')
            text = ' '.join(screen.replace('│', ' ').split())
            assert goal in text, text
            assert len(re.findall(r'\bat work\b', text)) == 1, text
            if shown:
                assert shown in text and '; Most' not in text, text
            print(f'Think condition: {goal!r} shown once')
        finally:
            terminal.close()


if __name__ == '__main__':
    # #717: "thermostat works" contains the letters of "at work" but does not state it.
    journey('see if my thermostat works', 'See if my thermostat works, at work. For: me.')
    # A condition the outcome already states as whole words is not repeated.
    journey('check the thermostat at work', 'Check the thermostat at work. For: me.')
    # Rounds 20 and 21 dogfood: a sentence joined with ";" kept its capital, as in "fails; Most are".
    journey('see the slip', 'See the slip, at work. For: me.', why='One IBAN in forty fails. Most are a swapped pair',
            shown='Why: One IBAN in forty fails. Most are a swapped pair.')
