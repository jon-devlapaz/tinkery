"""`tinkery think dream` and `tinkery garden note|adopt|dismiss`: agents add notes beside the
operator's pages, and only the operator turns one into a thought.
Uses the real binary, a TEST project, a TEST HOME and a clearly fake Pi. No provider calls."""
import json
from pathlib import Path
import tempfile

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

MINE = 'TEST: i want one quiet place 🌱 for the week’s recipes  \n'
PASTED = 'TEST pasted post: "you need to be building evals unique to your agent"'
FAKE_PI = '''#!/usr/bin/env python3
import json, pathlib, sys
root = pathlib.Path(__file__).parent
request = sys.stdin.read()
with (root / 'calls').open('a') as log:
    log.write(json.loads(request).get('kind', '?') + '\\n')
(root / 'request.json').write_text(request)
print((root / 'reply').read_text())
'''

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-think-dream-') as directory:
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
    garden = 'TEST kitchen'

    def tinkery(*args, words=None):
        done = subprocess.run([str(BINARY), *args], input=(words or '').encode(), env=env, capture_output=True)
        return done.returncode, (json.loads(done.stdout) if done.returncode == 0 else None), done.stderr.decode()

    def read():
        return tinkery('garden', 'read', str(project), garden)[1]

    def dream(reply):
        (root / 'reply').write_text(json.dumps(reply))
        return tinkery('--operator', 'agent', '--shape-pi', '--shape-budget', '4', '--model', 'test/replay',
                       '--pi-command', str(pi), 'think', 'dream', str(project), garden)

    def calls():
        log = root / 'calls'
        return log.read_text().split() if log.exists() else []

    # A garden with no thoughts sends nothing.
    code, _, error = dream({'notes': []})
    assert code == 1 and 'Nothing was sent.' in error and calls() == [], error
    mine = tinkery('garden', 'save', str(project), garden, words=MINE)[1]['page']
    pasted = tinkery('garden', 'save', str(project), garden, words=PASTED)[1]['page']
    code, _, error = dream({'notes': []})
    assert code == 0 and calls() == ['garden-dream'], (code, error)

    # An agent adds a resource on its own. The same note again changes nothing.
    code, added, error = tinkery('garden', 'note', str(project), garden, '--by', 'scout', '--kind', 'resource',
                                 '--about', mine, words='TEST https://example.com/meal-plans')
    assert code == 0 and added['created'], error
    assert tinkery('garden', 'note', str(project), garden, '--by', 'scout', '--kind', 'resource',
                   '--about', mine, words='TEST https://example.com/meal-plans')[1]['created'] is False
    # No agent writes as the operator, and a note is about pages that exist.
    assert 'never as the operator' in tinkery('garden', 'note', str(project), garden, '--by', 'operator',
                                              '--kind', 'finding', words='TEST')[2]
    assert 'is not a page in this garden' in tinkery('garden', 'note', str(project), garden, '--by', 'scout',
                                                     '--kind', 'finding', '--about', 'thought-0.md', words='TEST')[2]

    # A dream keeps only notes whose quotes are exact spans of the operator's thoughts.
    code, dreamt, error = dream({'notes': [
        {'kind': 'question', 'words': 'TEST: which week, this one or every week?',
         'quotes': [{'page': mine, 'text': "the week’s recipes"}]},
        {'kind': 'goal-guess', 'words': 'TEST: build evals', 'quotes': [{'page': mine, 'text': 'evals unique'}]},
        {'kind': 'want', 'words': 'TEST: unknown kind', 'quotes': [{'page': mine, 'text': 'recipes'}]},
    ]})
    assert code == 0 and len(dreamt['kept']) == 1 and dreamt['dropped'] == 2, (dreamt, error)
    assert "> the week’s recipes\n— " + mine in dreamt['kept'][0]['words']
    request = json.loads((root / 'request.json').read_text())
    assert [t['words'] for t in request['thoughts']] == sorted([MINE, PASTED], key=lambda w: [mine, pasted].index(
        next(t['page'] for t in request['thoughts'] if t['words'] == w)))
    assert [n['by'] for n in request['notes']] == ['scout'], 'open notes go with the dream, marked as not the operator'

    # Notes never become pages, so Ask and Think never see them.
    shown = read()
    assert sorted(p['page'] for p in shown['pages']) == sorted([mine, pasted])
    assert [(n['by'], n['kind']) for n in shown['notes']] == [('scout', 'resource'), ('dream', 'question')]

    # The operator dismisses the question and adopts the resource. Nothing is deleted.
    question = shown['notes'][1]['page']
    resource = shown['notes'][0]['page']
    assert tinkery('garden', 'dismiss', str(project), garden, question)[0] == 0
    code, adopted, error = tinkery('garden', 'adopt', str(project), garden, resource)
    assert code == 0, error
    shown = read()
    assert shown['notes'] == []
    assert adopted['page'] in [p['page'] for p in shown['pages']]
    assert next(p for p in shown['pages'] if p['page'] == adopted['page'])['words'] == 'TEST https://example.com/meal-plans'
    assert sorted((v['by'], v['adopted'], v['dismissed']) for v in shown['verdicts']) == [('dream', 0, 1), ('scout', 1, 0)]
    assert 'not open in this garden' in tinkery('garden', 'adopt', str(project), garden, question)[2]

    # A dismissed note never comes back, from a dream or an agent.
    dream({'notes': [{'kind': 'question', 'words': 'TEST: which week, this one or every week?',
                      'quotes': [{'page': mine, 'text': "the week’s recipes"}]}]})
    assert read()['notes'] == []
    assert calls() == ['garden-dream'] * 3
print('think dream and garden notes: ok')
