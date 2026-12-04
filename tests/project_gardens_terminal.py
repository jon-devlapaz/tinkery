"""File a thought and a confirmed Think, close the real terminal, and find each in its garden."""
import json
import os
from pathlib import Path
import tempfile

import test_launch
from think_history_terminal import MENU, Terminal

PICK = 'Save this Think to a goal garden'
TOOLS = 'Learning tools'
POST = 'Post Office'
CUE = 'Recall the curve command after the reference card closes.'
PARCEL = 'Use A, B, C to show where the parcel went missing.'
FOLLOWUP = 'Ask an open question before offering the first hint.'
# Only the local drafting fixture receives these words.
HOST = '''#!/usr/bin/env python3
import json, sys
r = json.load(sys.stdin)
_print = print
def print(text='', *args, **kwargs):  # TEST: who and why quote the words, as a live reply must
    try:
        value = json.loads(text)
    except (TypeError, ValueError):
        value = None
    if isinstance(value, dict) and 'parts' in value and 'quotes' not in value:
        words = r['sources'][0]['text'].strip()[:40]
        value['quotes'] = dict(who=words, why=words)
        text = json.dumps(value)
    _print(text, *args, **kwargs)
if r.get('kind') == 'decision-review':
    result = {'decisions': []}
else:
    result = {'parts': {'who': 'Learners', 'outcome': 'trace a missing parcel',
        'why': 'the route contains evidence', 'done_when': 'the learner identifies the missing step'},
        'other_goals': ['Preserve the route map.'], 'deferred': ['Print the parcel card.'], 'questions': []}
print(json.dumps(result))
'''


def paste(text):
    return b'\x1b[200~' + text.encode() + b'\x1b[201~'


def journey(root, size=(100, 30)):
    project = root / 'project'
    project.mkdir()
    test_launch.run(['git', 'init', '-q', project], env=test_launch.environment(), check=True)
    host = root / 'local-drafter'
    host.write_text(HOST)
    host.chmod(0o700)
    records = root / 'records'
    args = ['--operator', 'agent', '--record-root', records, '--seed-session-root', root / 'sessions']
    screens = {}
    def launch(*options, checkout=project):
        return Terminal(checkout, *size, [*args, *options], home=root / 'TEST-home')

    # Start directly in Think. Cancel once and check that browsing made no project files.
    terminal = launch('--shape-budget', '0')
    try:
        terminal.wait(lambda screen: "What's on your mind?" in screen)
        terminal.send(paste(CUE), CUE)
        # The first save in a project asks where. Esc keeps the words and files nothing.
        terminal.send(b'\r', PICK)
        terminal.send(b'\x1b', CUE)
        assert not (project / 'tink-wiki').exists()
        terminal.send(b'\r', PICK)
        terminal.send(b'n', 'New garden name')
        terminal.send(paste(TOOLS), TOOLS)
        screens['First thought filed'] = terminal.send(b'\r', 'Thought saved in ' + TOOLS)
        os.write(terminal.master, b'\x1b')
        assert terminal.process.wait(timeout=5) == 0
    finally:
        terminal.close()

    terminal = launch('--home', '--shape-pi', '--shape-budget', '2', '--model', 'test/model',
                      '--pi-command', host)
    try:
        terminal.wait(lambda screen: MENU in screen)
        terminal.send(b'1', "What's on your mind?")
        # Round 2 dogfood: help named a "2 in the choice" that garden saving never shows.
        terminal.send(b'\x1bOP', 'How it works')
        words = ' '.join(terminal.send(b'h', 'Saving').split())
        assert 'Before sending, Enter or Ctrl-S saves exact' in words, words
        assert '2 in the choice' not in words, words
        terminal.send(b'\x1bOP', "What's on your mind?")
        terminal.send(paste(PARCEL), PARCEL)
        # Enter saves at once in the last garden; F1 clarifies that save into a goal.
        terminal.send(b'\r', 'Thought saved in ' + TOOLS)
        terminal.send(b'\x1bOP', 'Clarify it into a goal')
        terminal.send(terminal.screen.pick('Clarify it into a goal'), 'Ready for your review')
        terminal.send(b'\x1bOP', 'Review the goal')
        screens['Goal review'] = terminal.send(terminal.screen.pick('Review the goal'), 'You are confirming')
        # Review names the garden saved in last; Tab picks another before confirming.
        assert 'The goal files in ' + TOOLS in ' '.join(screens['Goal review'].split())
        screens['Garden choice from review'] = terminal.send(b'\t', PICK)
        assert TOOLS in screens['Garden choice from review']
        terminal.send(b'n', 'New garden name')
        terminal.send(paste(POST), POST)
        terminal.send(b'\r', 'You are confirming')
        assert not (project / 'tink-wiki/gardens' / POST).exists(), 'Choosing a garden wrote it'
        screens['Confirmed goal filed'] = terminal.send(b'confirm\r', 'Filed in ' + POST)
        terminal.send(b'\x1b', MENU)
        terminal.send(b'1', "What's on your mind?")
        terminal.send(paste(FOLLOWUP), FOLLOWUP)
        screens['Saved in the last garden'] = terminal.send(b'\r', 'Thought saved in ' + POST)
        terminal.send(b'\x1b', MENU)
        terminal.quit()
    finally:
        terminal.close()

    record, = [json.loads(p.read_text()) for p in records.glob('*.json')]
    goal = record['goal']
    pages = project / 'tink-wiki/gardens'
    assert sorted(p.name for p in pages.iterdir()) == [TOOLS, POST]
    goal_page, = (pages / POST / 'thinks').glob('goal-*.md')
    assert goal in goal_page.read_text() and PARCEL in goal_page.read_text()

    assert 'Preserve the route map.' in goal_page.read_text()
    assert 'Print the parcel card.' in goal_page.read_text()

    # Restart inside a linked checkout. Navigate only through Home and Tend.
    linked = root / 'linked'
    git = ['git', '-C', project, '-c', 'user.name=TEST', '-c', 'user.email=test@example.invalid',
           '-c', 'commit.gpgsign=false']
    test_launch.run([*git, 'commit', '-q', '--allow-empty', '-m', 'TEST project'],
                    env=test_launch.environment(), check=True)
    test_launch.run([*git, 'worktree', 'add', '-q', '--detach', linked],
                    env=test_launch.environment(), check=True)
    terminal = launch('--home', '--shape-budget', '0', checkout=linked)
    try:
        terminal.wait(lambda screen: MENU in screen)
        screens['Tend after restart'] = terminal.send(b'2', 'Goal gardens')
        assert TOOLS in screens['Tend after restart'] and POST in screens['Tend after restart']
        screens[TOOLS] = terminal.send(b'\r', 'Thought · ' + CUE)
        assert FOLLOWUP not in screens[TOOLS] and 'Goal · ' not in screens[TOOLS]
        screens['First original'] = terminal.send(b'\r', 'g open in Think')
        assert CUE in screens['First original']
        terminal.send(b'\x1b', 'enter read')
        terminal.send(b'\x1b', 'Goal gardens')
        terminal.send(b'\x1b[B', '› ' + POST)
        screens[POST] = terminal.send(b'\r', 'Goal · ')
        assert FOLLOWUP in screens[POST] and CUE not in screens[POST]
        screens['Reopened goal'] = terminal.send(b'\r', goal.splitlines()[-1])
        for line in goal.splitlines():
            assert line in screens['Reopened goal']
        terminal.quit()
    finally:
        terminal.close()
    assert not (linked / 'tink-wiki').exists()
    return screens


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-project-gardens-') as directory:
        journey(Path(directory).resolve())
