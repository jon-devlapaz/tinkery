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

print(json.dumps({'journey': 'think ask', 'provider': 'stub', 'requests': 17}))
