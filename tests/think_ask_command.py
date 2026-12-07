"""`tinkery think ask`: Ask this garden, one model request over a garden's thoughts.
Uses the real binary, a TEST project, a TEST HOME and a clearly fake Pi. No provider calls."""
import hashlib
import json
from pathlib import Path
import tempfile

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

FIRST = 'TEST: i keep losing recipes 😩 across\r\nthree apps  \n'
SECOND = 'TEST maybe one quiet place for the week’s recipes?'
DECISION = 'TEST decided: no accounts.'
FAKE_PI = '''#!/usr/bin/env python3
import json, pathlib, sys
root = pathlib.Path(__file__).parent
request = sys.stdin.read()
with (root / 'calls').open('a') as log:
    log.write(json.loads(request).get('kind', '?') + '\\n')
(root / 'request.json').write_text(request)
print((root / 'reply').read_text())
'''


def tree(*folders):
    files = {}
    for folder in folders:
        for path in sorted(Path(folder).rglob('*')) if Path(folder).exists() else []:
            if path.is_file():
                files[str(path)] = hashlib.sha256(path.read_bytes()).hexdigest()
    return files


with tempfile.TemporaryDirectory(prefix='tinkery-TEST-think-ask-') as directory:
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

    def save(garden, words):
        done = subprocess.run([str(BINARY), 'garden', 'save', str(project), garden],
                              input=words.encode(), env=env, capture_output=True, check=True)
        return json.loads(done.stdout)['page']

    def ask(garden='TEST kitchen', model=True, reply=None, budget='64'):
        if reply is not None:
            (root / 'reply').write_text(reply if isinstance(reply, str) else json.dumps(reply))
        command = [str(BINARY), '--operator', 'human']
        if model:
            command += ['--shape-pi', '--shape-budget', budget, '--model', 'test/replay',
                        '--pi-command', str(pi)]
        command += ['--seed-session-root', str(root / 'sessions'), '--record-root',
                    str(root / 'records'), 'think', 'ask', str(project), garden]
        done = subprocess.run(command, env=env, capture_output=True)
        answer = json.loads(done.stdout) if done.returncode == 0 else None
        return done.returncode, answer, done.stderr.decode()

    def calls():
        log = root / 'calls'
        return log.read_text().split() if log.exists() else []

    # A garden with no thoughts sends nothing.
    code, _, error = ask(reply={'goal': None})
    assert code == 1 and 'no thoughts to ask about. Nothing was sent.' in error, error
    assert calls() == []

    first = save('TEST kitchen', FIRST)
    second = save('TEST kitchen', SECOND)
    decision = save('TEST kitchen', DECISION)
    subprocess.run([str(BINARY), 'garden', 'retype', str(project), 'TEST kitchen', decision,
                    'decision'], env=env, capture_output=True, check=True)
    elsewhere = save('TEST garage', 'TEST i want one quiet place for tools.')
    before = tree(project, root / 'records', root / 'sessions', home)

    # Without a model nothing is sent.
    code, _, error = ask(model=False)
    assert code == 1 and 'No model is set up for Think. Nothing was sent.' in error, error
    assert calls() == []

    # No goal yet: one request, carrying only this garden's thoughts, exactly.
    code, answer, error = ask(reply={'goal': None})
    assert code == 0, error
    assert answer == {'goal': None, 'garden': 'TEST kitchen', 'model': 'test/replay'}, answer
    assert calls() == ['garden-ask'], calls()
    sent = json.loads((root / 'request.json').read_text())
    assert sorted((t['page'], t['words']) for t in sent['thoughts']) == sorted(
        [(first, FIRST), (second, SECOND)]), sent

    # One goal, with the exact thoughts that point to it.
    quotes = [{'page': first, 'text': 'i keep losing recipes 😩 across\r\nthree apps'},
              {'page': second, 'text': 'one quiet place for the week’s recipes'}]
    code, answer, error = ask(reply={'goal': 'Keep the week’s recipes in one quiet place.',
                                     'quotes': quotes})
    assert code == 0, error
    assert answer['goal'] == 'Keep the week’s recipes in one quiet place.', answer
    assert answer['quotes'] == quotes, answer

    # A fenced reply with prose around it still reads.
    fenced = '```json\n' + json.dumps({'goal': 'G', 'quotes': quotes[:1]}) + '\n```\nHope this helps.'
    code, answer, error = ask(reply=fenced)
    assert code == 0 and answer['quotes'] == quotes[:1], error

    # Any quote that is not an exact span of the thought it names is refused, and nothing shows.
    refused = 'quoted words that are not in this garden’s thoughts exactly'.replace('’', "'")
    for bad in [
        [quotes[0], {'page': second, 'text': 'One quiet place for the week’s recipes'}],
        [{'page': first, 'text': 'i keep losing recipes across three apps'}],
        [{'page': second, 'text': 'i keep losing recipes'}],
        [{'page': elsewhere, 'text': 'one quiet place for tools'}],
        [{'page': decision, 'text': 'no accounts'}],
        [{'page': first, 'text': '   '}],
        [{'page': first}],
    ]:
        code, answer, error = ask(reply={'goal': 'Keep recipes together.', 'quotes': bad})
        assert code == 1 and refused in error and 'Keep recipes' not in error, (bad, error)

    # A goal without quotes, or a goal that is not text, is refused.
    code, _, error = ask(reply={'goal': 'Keep recipes together.', 'quotes': []})
    assert code == 1 and 'without quoting your thoughts' in error, error
    code, _, error = ask(reply={'goal': 3})
    assert code == 1 and 'goal is not text' in error, error

    # A reply that does not say whether a goal is here is refused, never read as "no goal".
    for bad in ['[1, 2]', '"hello"', 'null', '{"error": "overloaded"}', 'not json']:
        code, answer, error = ask(reply=bad)
        assert code == 1 and answer is None, (bad, answer)
        assert 'Nothing is shown' in error or 'Unreadable' in error, (bad, error)

    # A spent launch allowance sends nothing.
    sent_before = len(calls())
    code, _, error = ask(reply={'goal': None}, budget='0')
    assert code == 1 and len(calls()) == sent_before, error

    # Asking wrote nothing: the project, the records, the sessions and HOME are unchanged.
    assert tree(project, root / 'records', root / 'sessions', home) == before
    assert len(calls()) == 17, calls()

    # A mark on a shown goal is one line in the records' asks.jsonl, and calls no model.
    def mark(word, shown, garden='TEST kitchen'):
        words = shown if isinstance(shown, str) else json.dumps(shown)
        done = subprocess.run([str(BINARY), '--operator', 'human', '--record-root',
                               str(root / 'records'), 'think', 'mark', str(project), garden, word],
                              input=words.encode(), env=env, capture_output=True)
        return done.returncode, done.stderr.decode()

    asks = root / 'records' / 'asks.jsonl'
    shown = {'goal': 'Keep the week’s recipes in one quiet place.', 'quotes': quotes,
             'garden': 'TEST kitchen', 'model': 'test/replay'}
    code, error = mark('still', shown)
    assert code == 0, error
    code, error = mark('not', shown)
    assert code == 0, error
    lines = [json.loads(line) for line in asks.read_text().splitlines()]
    assert [line['mark'] for line in lines] == ['still', 'not'], lines
    assert lines[0]['goal'] == shown['goal'] and lines[0]['quotes'] == quotes, lines
    assert lines[0]['garden'] == 'TEST kitchen' and lines[0]['model'] == 'test/replay', lines
    assert lines[0]['project'] == str(project.resolve()) and lines[0]['at'].endswith('Z'), lines
    assert len(calls()) == 17, 'marking calls no model'
    assert asks.stat().st_mode & 0o777 == 0o600, oct(asks.stat().st_mode)
    assert tree(project) == {k: v for k, v in before.items() if k.startswith(str(project))}, 'a mark writes nothing to the garden'

    # A mark keeps nothing unless it is still, not, wrong or aim, on a goal whose quotes are exact now.
    for word, bad, garden, why in [
        ('maybe', shown, 'TEST kitchen', 'A mark is still, not, wrong or aim'),
        ('still', {'goal': None}, 'TEST kitchen', 'Only a goal can be marked'),
        ('still', {**shown, 'quotes': [{'page': second, 'text': 'One quiet place'}]},
         'TEST kitchen', 'not in this garden'),
        ('still', shown, 'TEST garage', 'not in this garden'),
        ('still', 'not json', 'TEST kitchen', 'not JSON'),
    ]:
        size = asks.stat().st_size
        code, error = mark(word, bad, garden)
        assert code == 1 and asks.stat().st_size == size, (word, bad, error)
        assert why in error and 'Nothing was kept.' in error, error

    # Aim higher: one request on a shown goal, checked again first. A rung without a check is
    # dropped, and the shown goal never changes.
    def aim(shown, reply=None, model=True, budget='64'):
        if reply is not None:
            (root / 'reply').write_text(reply if isinstance(reply, str) else json.dumps(reply))
        command = [str(BINARY), '--operator', 'human']
        if model:
            command += ['--shape-pi', '--shape-budget', budget, '--model', 'test/replay',
                        '--pi-command', str(pi)]
        command += ['--record-root', str(root / 'records'), 'think', 'aim', str(project),
                    'TEST kitchen']
        words = shown if isinstance(shown, str) else json.dumps(shown)
        done = subprocess.run(command, input=words.encode(), env=env, capture_output=True)
        return done.returncode, json.loads(done.stdout) if done.returncode == 0 else None, done.stderr.decode()

    sent = len(calls())
    for bad, model, why in [
        (shown, False, 'No model is set up'),
        ({'goal': None}, True, 'Only a goal can aim higher'),
        ({**shown, 'quotes': [{'page': second, 'text': 'One quiet place'}]}, True, 'not in this garden'),
        ('not json', True, 'not JSON'),
    ]:
        code, _, error = aim(bad, model=model)
        assert code == 1 and why in error and 'Nothing was sent.' in error, (bad, error)
    assert len(calls()) == sent, 'a refused aim sends nothing'

    code, answer, error = aim(shown, reply={'rungs': [
        {'aim': 'Every recipe I cook this week is in one place.', 'check': 'I open one place on Sunday and find all seven.'},
        {'aim': 'Cooking for the week feels calm.', 'check': '  '},
        {'aim': 'The week’s recipes gather themselves.', 'check': 'A saved recipe lands there without me filing it.'},
        {'aim': 'A fourth rung.', 'check': 'Never shown.'},
    ]})
    assert code == 0, error
    assert calls()[-1] == 'aim-higher', calls()
    request = json.loads((root / 'request.json').read_text())
    assert request['goal'] == shown['goal'] and request['quotes'] == [q['text'] for q in quotes], request
    assert answer['goal'] == shown['goal'], answer
    assert [(r['rung'], r['aim']) for r in answer['rungs']] == [
        (1, 'Every recipe I cook this week is in one place.'),
        (3, 'The week’s recipes gather themselves.')], answer

    code, answer, error = aim(shown, reply={'rungs': [{'aim': 'Bigger.'}, {'check': 'seen'}]})
    assert code == 0 and answer['rungs'] == [], (answer, error)
    code, _, error = aim(shown, reply={'error': 'overloaded'})
    assert code == 1 and 'gave no rungs' in error, error
    code, _, error = aim(shown, reply={'rungs': []}, budget='0')
    assert code == 1 and calls().count('aim-higher') == 3, (error, calls())

    # The pick is kept with the tap record; an aim mark must name what was picked.
    size = asks.stat().st_size
    code, error = mark('aim', {**shown, 'picked': ''})
    assert code == 1 and 'names the aim picked' in error and asks.stat().st_size == size, error
    code, error = mark('aim', {**shown, 'picked': 'The week’s recipes gather themselves.'})
    assert code == 0, error
    last = json.loads(asks.read_text().splitlines()[-1])
    assert last['mark'] == 'aim' and last['picked'] == 'The week’s recipes gather themselves.', last
    assert last['goal'] == shown['goal'], last

    # The last kept answer reads back with no request: the latest still, not or wrong, and the aim
    # picked on it since. It shows only while its quotes are still exact.
    def last(garden='TEST kitchen'):
        done = subprocess.run([str(BINARY), '--operator', 'human', '--record-root', str(root / 'records'),
                               'think', 'last', str(project), garden], env=env, capture_output=True)
        assert done.returncode == 0, done.stderr.decode()
        return json.loads(done.stdout)

    sent = len(calls())
    kept = last()
    assert kept['mark'] == 'not' and kept['goal'] == shown['goal'] and kept['quotes'] == quotes, kept
    assert kept['pick'] is None, 'a pick shows only on a goal you still want'
    code, error = mark('wrong', shown)
    assert code == 0, error
    assert last()['mark'] == 'wrong' and last()['pick'] is None, last()
    code, error = mark('still', shown)
    assert code == 0, error
    code, error = mark('aim', {**shown, 'picked': 'Every recipe in one place.', 'check': '  I find all seven on Sunday. '})
    assert code == 0, error
    assert last()['mark'] == 'still', last()
    assert last()['pick'] == {'aim': 'Every recipe in one place.', 'check': 'I find all seven on Sunday.'}, last()
    assert last('TEST garage') == {'goal': None}, last('TEST garage')
    marks_before = asks.read_text()
    subprocess.run([str(BINARY), 'garden', 'retype', str(project), 'TEST kitchen', first, 'decision'],
                   env=env, capture_output=True, check=True)
    assert last() == {'goal': None}, 'a quote that is no longer a thought hides the kept answer'
    assert len(calls()) == sent and asks.read_text() == marks_before, 'reading back sends and writes nothing'

print(json.dumps({'journey': 'think ask', 'provider': 'stub', 'requests': 20, 'marks': 6}))
