"""Picking the model for Think from another surface: `tinkery think models` lists, and a step
takes `--shape-pi --harness H --model M` for itself alone. Uses the real binary, a TEST project, a
TEST HOME and a clearly fake Pi. No provider calls, and the saved model setup never changes."""
import json
from pathlib import Path
import tempfile

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

QUESTION = 'Who waters the beds?'
FAKE_PI = '''#!/usr/bin/env python3
import json, pathlib, sys
root = pathlib.Path(__file__).parent
if '--list-models' in sys.argv:
    print('provider  model     context  max-out  thinking  images')
    print('test      replay    1M       1K       yes       no')
    print('test      other     1M       1K       yes       no')
    sys.exit()
request = json.load(sys.stdin)
kind = request.get('kind', 'shape')
model = sys.argv[sys.argv.index('--model') + 1]
with (root / 'calls').open('a') as log:
    log.write(kind + ' ' + model + '\\n')
if kind == 'decision-review':
    print('{"decisions":[]}')
elif request.get('answered'):
    print(json.dumps({"parts": {"who": "I", "outcome": "water the garden beds on time",
                                "why": "the beds dried out last summer",
                                "done_when": "every bed is watered twice a week"},
                      "questions": []}))
else:
    print(json.dumps({"parts": {"outcome": "water the garden beds on time"},
                      "questions": [{"id": "who", "target": "who", "text": "''' + QUESTION + '''"}]}))
'''

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-think-models-') as directory:
    root = Path(directory)
    home = root / 'home'
    (home / '.config/tinkery').mkdir(parents=True)
    # The saved setup allows no responses: a step with a model chosen still thinks.
    saved = home / '.config/tinkery/model.json'
    saved.write_text(json.dumps({'harness': 'pi', 'model': 'test/replay', 'thinking': 'low',
                                 'calls': 0}))
    saved_bytes = saved.read_bytes()
    project = root / 'project'
    project.mkdir()
    env = subprocess.environment(home=home)
    subprocess.run(['git', 'init', '-q'], cwd=project, env=env, check=True)
    pi = root / 'TEST-pi'
    pi.write_text(FAKE_PI)
    pi.chmod(0o755)
    records = root / 'records'

    def calls():
        log = root / 'calls'
        return log.read_text().splitlines() if log.exists() else []

    # Listing names the saved model and each harness's models. It calls no model.
    done = subprocess.run([str(BINARY), '--shape-pi', '--pi-command', str(pi), 'think', 'models'],
                          env=env, capture_output=True)
    assert done.returncode == 0, done.stderr.decode()
    listed = json.loads(done.stdout)
    assert listed['saved'] == {'harness': 'pi', 'model': 'test/replay'}, listed
    by = {h['harness']: h for h in listed['harnesses']}
    assert by['pi'] == {'harness': 'pi', 'label': 'Pi', 'models': ['test/replay', 'test/other'],
                        'failed': None}, by
    assert by['claude-code']['label'] == 'Claude Code' and by['claude-code']['models'], by
    assert calls() == []

    # A Pi that cannot list says why; Claude Code's models still show.
    done = subprocess.run([str(BINARY), '--shape-pi', '--pi-command', str(root / 'TEST-no-pi'),
                           'think', 'models'], env=env, capture_output=True)
    listed = json.loads(done.stdout)
    by = {h['harness']: h for h in listed['harnesses']}
    assert by['pi']['models'] == [] and by['pi']['failed'], by
    assert by['claude-code']['models'], by

    done = subprocess.run([str(BINARY), 'garden', 'save', str(project), 'TEST beds'],
                          input=b'TEST: water the beds\n', env=env, capture_output=True, check=True)
    page = json.loads(done.stdout)['page']

    def step(*args, model='test/replay', stdin=b''):
        command = [str(BINARY), '--operator', 'human']
        if model:
            command += ['--shape-pi', '--harness', 'pi', '--model', model, '--pi-command', str(pi)]
        command += ['--seed-session-root', str(root / 'sessions'), '--record-root', str(records),
                    'think', 'step', str(project), 'TEST beds', page, *args]
        done = subprocess.run(command, input=stdin, env=env, capture_output=True)
        return done.returncode, json.loads(done.stdout) if done.returncode == 0 else None, \
            done.stderr.decode()

    # A model the harness would not accept is refused before anything is sent.
    code, _, error = step('read', model='nonsense')
    assert code == 1 and 'explicit model' in error, error
    assert calls() == []

    # The first guess comes from one model; the button names it and its harness.
    code, first, error = step('read', model='test/replay')
    assert code == 0, error
    assert first['model'] == 'test/replay' and first['harness'] == 'Pi', first
    assert calls() == ['shape test/replay', 'decision-review test/replay'], calls()
    code, _, error = step('shown', str(first['show']), model='test/other')
    assert code == 0, error

    # The answer goes to another model, chosen for this step alone.
    code, answered, error = step('answer', 'who', model='test/other', stdin=b'My neighbour and I.')
    assert code == 0, error
    assert answered['model'] == 'test/other', answered
    assert calls()[2:] == ['shape test/other', 'decision-review test/other'], calls()
    code, _, error = step('shown', str(answered['show']), model=None)
    assert code == 0, error

    # Confirming calls no model and needs none; the record names the model behind the goal.
    code, kept, error = step('confirm', answered['review_sha256'], model=None, stdin=b'confirm')
    assert code == 0 and kept['saved']['record_failed'] is None, (error, kept)
    assert len(calls()) == 4
    record = json.loads(next(records.rglob('*.json')).read_text())
    assert (record['origin'], record['harness'], record['model']) == ('live', 'pi', 'test/other'), record

    # Each reading keeps the model that made it.
    journal = json.loads(next((root / 'think-waiting').glob('*.json')).read_text())
    made = [s['by']['model'] for s in journal['steps'] if s['step'] == 'send']
    assert made == ['test/replay', 'test/other'], made

    # Nothing here changed the saved setup.
    assert saved.read_bytes() == saved_bytes

print('think models: list, a model per step, record names the goal\'s model, saved setup unchanged')
