"""`tinkery think step`: Think on a kept thought without a screen, as the phone drives it.
Uses the real binary, a TEST project, a TEST HOME and a clearly fake Pi. No provider calls."""
import fcntl
import hashlib
import json
import shutil
from pathlib import Path
import tempfile
import time

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

WORDS = 'TEST: a quiet 🌱 place to keep\r\nrecipes for the week  \n'
QUESTION = 'Who cooks from these recipes?'
FAKE_PI = '''#!/usr/bin/env python3
import json, pathlib, sys
root = pathlib.Path(__file__).parent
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
kind = request.get('kind', 'shape')
with (root / 'calls').open('a') as log:
    log.write(kind + '\\n')
if (root / 'fail').exists():
    sys.exit('TEST: the model is down')
if kind == 'decision-review':
    print('{"decisions":[]}')
elif request.get('answered'):
    print(json.dumps({"parts": {"who": "I", "outcome": "keep weekly recipes in one quiet place",
                                "why": "I cook for my family each week",
                                "done_when": "I find this week's recipe in one place"},
                      "questions": []}))
else:
    print(json.dumps({"parts": {"outcome": "keep weekly recipes in one quiet place"},
                      "questions": [{"id": "who", "target": "who", "text": "''' + QUESTION + '''"}]}))
'''

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-think-step-') as directory:
    root = Path(directory)
    home = root / 'home'
    home.mkdir()
    project = root / 'project'
    project.mkdir()
    env = subprocess.environment(home=home)
    subprocess.run(['git', 'init', '-q'], cwd=project, env=env, check=True)
    pi = root / 'TEST-pi'
    pi.write_text(FAKE_PI)
    pi.chmod(0o755)
    records = root / 'records'

    done = subprocess.run([str(BINARY), 'garden', 'save', str(project), 'TEST kitchen'],
                          input=WORDS.encode(), env=env, capture_output=True, check=True)
    page = json.loads(done.stdout)['page']

    def step(*args, stdin=b'', model=True, operator='human'):
        command = [str(BINARY)]
        if operator:
            command += ['--operator', operator]
        if model:
            command += ['--shape-pi', '--shape-budget', '64', '--model', 'test/replay',
                        '--pi-command', str(pi)]
        command += ['--seed-session-root', str(root / 'sessions'), '--record-root', str(records),
                    'think', 'step', str(project), 'TEST kitchen', page, *args]
        done = subprocess.run(command, input=stdin, env=env, capture_output=True)
        answer = json.loads(done.stdout) if done.returncode == 0 else None
        return done.returncode, answer, done.stderr.decode()

    def calls():
        log = root / 'calls'
        return log.read_text().split() if log.exists() else []

    def pages(kind):
        done = subprocess.run([str(BINARY), 'garden', 'read', str(project), 'TEST kitchen'],
                              env=env, capture_output=True, check=True)
        return [p for p in json.loads(done.stdout)['pages'] if p['kind'] == kind]

    # Nobody is named: no step acts.
    code, _, error = step('look', operator=None)
    assert code == 1 and error.startswith('Tinkery refused: think step needs --operator'), error

    # Looking calls no model and keeps nothing; it names the model for the button.
    code, look, _ = step('look')
    assert code == 0, look
    assert look['words'] == WORDS and look['model'] == 'test/replay', look
    assert look['guess'] is None and look['question'] is None and look['saved'] is None, look
    assert calls() == [] and not (root / 'think-waiting').exists()

    # A page that is not a thought in this garden is refused.
    done = subprocess.run([str(BINARY), '--operator', 'human', 'think', 'step', str(project),
                           'TEST kitchen', 'thought-0.md', 'look'],
                          env=env, capture_output=True)
    assert done.returncode == 1 and 'keeps no thought named' in done.stderr.decode()

    # Without a model nothing is sent.
    code, _, error = step('read', model=False)
    assert code == 1 and 'No model is set up for Think' in error, error
    assert calls() == []

    # Read: one reading, two requests, the thought's words first and exactly.
    code, first, error = step('read')
    assert code == 0, error
    assert calls() == ['shape', 'decision-review'], calls()
    assert first['question']['text'] == QUESTION, first
    assert first['guess'] is not None and first['show'] == 1, first

    # The next step happens in a later second, so its turns cannot share the reading's time.
    time.sleep(1.1)

    # Reading again with a guess already there is out of turn.
    code, _, error = step('read')
    assert code == 1 and 'already has a guess' in error, error
    assert len(calls()) == 2

    # The phone reports the guess it showed; that calls no model.
    code, shown, _ = step('shown', '1')
    assert code == 0 and shown['show'] is None, shown
    code, _, error = step('shown', '7')
    assert code == 1 and 'not the guess' in error, error

    # Another run holds the thought: a step refuses and changes nothing. Looking says so.
    waiting = root / 'think-waiting'
    lock = next(waiting.glob('*.lock'))
    with lock.open('a') as held:
        fcntl.flock(held, fcntl.LOCK_EX)
        code, _, error = step('answer', 'who', stdin=b'My family and I.')
        assert code == 1 and 'already thinking about this thought' in error, error
        code, look, _ = step('look')
        assert code == 0 and look['thinking'] is True, look
    assert len(calls()) == 2

    # Leaving keeps the question: a later run picks it up from the waiting file, with no call.
    code, look, _ = step('look')
    assert look['question']['text'] == QUESTION and look['thinking'] is False, look
    assert len(calls()) == 2

    # An answer names its question. One meant for another question is refused and sends nothing.
    code, _, error = step('answer', 'TEST-other', stdin=b'My family and I.')
    assert code == 1 and 'no longer the one asked' in error, error
    assert len(calls()) == 2

    # Answer the one question in focus.
    code, answered, error = step('answer', 'who', stdin='My family and I.'.encode())
    assert code == 0, error
    assert calls() == ['shape', 'decision-review'] * 2, calls()
    assert answered['question'] is None, answered
    assert answered['answers'] == [{'question': QUESTION, 'words': 'My family and I.'}], answered
    goal = answered['guess']['goal']
    # The review is everything the goal saves; its hash binds what the page showed.
    review = answered['review']
    assert review['goal'] == goal and review['open'] == [] and review['choices'] == [], review
    assert set(review) == {'goal', 'parts', 'other_goals', 'deferred', 'open', 'choices',
                           'approaches'}, review
    digest = answered['review_sha256']
    assert len(digest) == 64 and digest != hashlib.sha256(goal.encode()).hexdigest()

    # Confirm needs the page to have shown this goal, the typed word and the shown goal's hash.
    code, _, error = step('confirm', digest, stdin=b'confirm')
    assert code == 1 and 'has not shown this goal' in error, error
    code, _, _ = step('shown', str(answered['show']))
    assert code == 0
    code, _, error = step('confirm', digest, stdin=b'yes')
    assert code == 1 and 'Type confirm' in error, error
    code, _, error = step('confirm', '0' * 64, stdin=b'confirm')
    assert code == 1 and 'goal changed since the page showed it' in error, error
    assert pages('goal') == [] and not (root / 'sessions').exists()

    # A replay that no longer matches what was recorded refuses, and calls no model.
    journal = next(waiting.glob('*.json'))
    kept = journal.read_text()
    tampered = json.loads(kept)
    tampered['steps'][0]['request_key'] = 'TEST-changed'
    journal.write_text(json.dumps(tampered))
    code, _, error = step('look')
    assert code == 1 and 'Tinkery changed' in error, error
    journal.write_text(kept)
    # Looking never creates the lock, so a refused look leaves nothing behind either.
    assert len(list(waiting.glob('*.lock'))) == 1

    # Confirm saves the goal, files it in the thought's own garden, and adds no thought.
    # One line ending after the word, as `echo confirm` sends, is accepted.
    code, saved, error = step('confirm', digest, stdin=b'confirm\n')
    assert code == 0, error
    assert saved['saved'] == {'goal': goal, 'garden': 'TEST kitchen', 'page': pages('goal')[0]['page'], 'filing_failed': None,
                              'record_failed': None}, saved
    assert [p['goal'] for p in pages('goal')] == [goal]
    assert [p['words'] for p in pages('thought')] == [WORDS]
    assert len(calls()) == 4
    # The goal page keeps the words and both guesses the phone showed.
    goal_page = (project / 'tink-wiki/gardens/TEST kitchen/thinks' / pages('goal')[0]['page']).read_bytes().decode()
    assert '## Original words 1\n\n' + WORDS in goal_page, goal_page
    assert '## Tinkery reading (a guess) 2' in goal_page, goal_page

    # The record says where it was confirmed and keeps each turn at its own time.
    record = json.loads(next(records.rglob('*.json')).read_text())
    assert record['goal'] == goal, record
    confirmation = record['goal_confirmation']
    assert confirmation['action'] == 'typed confirm on the phone page, under the whole goal', confirmation
    assert confirmation['declaration'] == 'declared: human', confirmation
    times = [t['at'] for t in record['turns']]
    assert times == sorted(times) and times[0] < times[-1], times

    # After the save: confirming again changes nothing, and new answers are refused.
    code, again, _ = step('confirm', digest, stdin=b'confirm')
    assert code == 0 and again['saved'] == saved['saved'], again
    assert len(pages('goal')) == 1
    code, _, error = step('answer', 'who', stdin=b'More.')
    assert code == 1 and 'already has a goal' in error, error

    # Shape accepts the filed goal, not a path or a guessed directory name.
    def shape(*action, stdin=b'', budget='1'):
        command = [str(BINARY), '--operator', 'human', '--shape-pi', '--shape-budget', budget,
                   '--model', 'test/replay', '--pi-command', str(pi), '--seed-session-root', str(root / 'sessions'),
                   '--record-root', str(records), 'seed', 'garden', 'TEST kitchen', saved['saved']['page'], *action]
        return subprocess.run(command, cwd=project, input=stdin, env=env, capture_output=True)

    session = next((root / 'sessions').iterdir()).rename(root / 'sessions/renamed')
    initial = json.loads(shape('show').stdout)
    assert initial['goal'] == goal and initial['now']['stage'] == 'waiting'
    assert Path(initial['scope']['folder']).resolve() == project.resolve()
    token = initial['scope']['token']
    duplicate = shutil.copytree(session, root / 'sessions/duplicate')
    assert b'No unique private session' in shape('look', token).stderr
    shutil.rmtree(duplicate)
    assert b'setup changed' in shape('look', token, budget='2').stderr
    asked = json.loads(shape('look', token).stdout)
    assert asked['now']['stage'] == 'question'
    assert b'question or drafting setup changed' in shape('answer', token, stdin=b'old').stderr
    assert json.loads(shape('show').stdout) == asked and len(calls()) == 4

    # Discard forgets the waiting questions, and the goal stays in the garden.
    code, fresh, _ = step('discard')
    assert code == 0 and fresh['guess'] is None and fresh['saved'] is None, fresh
    assert not list(waiting.glob('*.json'))
    assert len(pages('goal')) == 1 and len(calls()) == 4

    # A failed reading is shown, keeps the words, and reading again retries it.
    (root / 'fail').touch()
    code, failed, error = step('read')
    assert code == 0, error
    assert failed['failed'] and failed['question'] is None and failed['review'] is None, failed
    assert len(calls()) == 5
    (root / 'fail').unlink()
    code, retried, error = step('read')
    assert code == 0 and retried['failed'] is None, (error, retried)
    assert retried['question']['text'] == QUESTION, retried
    calls_before = len(calls())

    # Skip names its question too, and calls no model.
    code, _, error = step('skip', 'TEST-other')
    assert code == 1 and 'no longer the one asked' in error, error
    code, skipped, error = step('skip', 'who')
    assert code == 0 and skipped['question'] is None, (error, skipped)
    assert len(calls()) == calls_before

    # Discard works even when the waiting questions no longer replay.
    journal = next(waiting.glob('*.json'))
    tampered = json.loads(journal.read_text())
    tampered['steps'][0]['request_key'] = 'TEST-changed'
    journal.write_text(json.dumps(tampered))
    code, _, error = step('look')
    assert code == 1 and 'Tinkery changed' in error, error
    code, fresh, error = step('discard')
    assert code == 0 and fresh['guess'] is None, error
    assert not list(waiting.glob('*.json'))

print('think step: read, answer, skip, retry, shown, confirm, discard, lock and replay checked')
