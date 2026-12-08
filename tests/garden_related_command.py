"""`tinkery garden related`: which pages of a garden are close in meaning, by a local embedding model.
Uses the real binary in a temporary TEST project with a fake curl standing in for Ollama. No network."""
import json
from pathlib import Path
import tempfile

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-related-') as directory:
    root = Path(directory)
    (root / 'home').mkdir()
    project = root / 'project'
    project.mkdir()
    env = subprocess.environment(home=root / 'home')
    subprocess.run(['git', 'init', '-q'], cwd=project, env=env, check=True)
    log = root / 'calls'
    # Fake curl: logs the URL and body it was given, and embeds each text by the TEST words it holds.
    curl = root / 'TEST-curl'
    curl.write_text(f'''#!/usr/bin/env python3
import json, pathlib, re, sys
args = sys.argv[1:]
body = json.loads(pathlib.Path(args[args.index('--data-binary') + 1][1:]).read_text())
with open({str(log)!r}, 'a') as f:
    f.write(json.dumps({{'url': args[-1], 'body': body, 'args': args}}) + '\\n')
if pathlib.Path({str(root / 'down')!r}).exists():
    print('curl: (7) Failed to connect', file=sys.stderr)
    sys.exit(7)
axes = ['TESTcat', 'TESTdog', 'TESTrent']
given = lambda t: re.search(r'TESTvec(\\[[^\\]]*\\])', t)
vec = lambda t: json.loads(given(t).group(1)) if given(t) else [1.0 if a in t else 0.05 for a in axes]
print(json.dumps({{'embeddings': [vec(t) for t in body['input']]}}))
''')
    curl.chmod(0o755)
    fake = ['--curl', str(curl)]

    def garden(*args, words=b''):
        done = subprocess.run([str(BINARY), 'garden', *args], input=words, env=env, capture_output=True, timeout=60)
        return done.returncode, json.loads(done.stdout) if done.returncode == 0 else None, done.stderr.decode()

    def save(words):
        return garden('save', str(project), 'TEST pets', words=words.encode())[1]['page']

    cat1, cat2 = save('TESTcat purrs'), save('TESTcat sleeps all day')
    dog1, dog2 = save('TESTdog barks'), save('TESTdog fetches')
    rent = save('TESTrent is due')
    garden('add', str(project), 'TEST pets', rent, words=b'TESTrent again')
    before = sorted(p.relative_to(project) for p in project.rglob('*'))

    code, answer, error = garden('related', str(project), 'TEST pets', *fake)
    assert code == 0, error
    pairs = {frozenset((l['a'], l['b'])) for l in answer['lines']}
    assert frozenset((cat1, cat2)) in pairs and frozenset((dog1, dog2)) in pairs, answer
    assert not any(rent in p for p in pairs), 'a page close to nothing stands alone'
    assert sorted(map(sorted, answer['groups'])) == sorted([sorted([cat1, cat2]), sorted([dog1, dog2])]), answer
    assert answer['model'] == 'nomic-embed-text'
    [call] = [json.loads(l) for l in log.read_text().splitlines()]
    assert call['url'] == 'http://127.0.0.1:11434/api/embed', call
    assert call['body']['model'] == 'nomic-embed-text'
    assert call['args'][call['args'].index('--noproxy') + 1] == '*', 'a proxy variable cannot carry the text off this Mac'
    assert any('TESTrent again' in t for t in call['body']['input']), 'addenda count toward meaning'
    assert sorted(p.relative_to(project) for p in project.rglob('*')) == before, 'related writes nothing'

    # Strict: a link must clear a floor and stand out from the garden's usual pair.
    sky = [garden('save', str(project), 'TEST sky', words=w.encode())[1]['page']
           for w in ['TESTvec[1,0,1]', 'TESTvec[0,1,1]']]
    code, answer, error = garden('related', str(project), 'TEST sky', *fake)
    assert code == 0 and answer['lines'] == [] and answer['groups'] == [], ('each other\'s closest, yet too far apart', answer)
    topic = [garden('save', str(project), 'TEST topic', words=w.encode())[1]['page']
             for w in ['TESTvec[1,0.5,0]', 'TESTvec[1,0.5,0.05]', 'TESTvec[1,0,0.5]', 'TESTvec[1,0.05,0.5]']]
    code, answer, error = garden('related', str(project), 'TEST topic', *fake)
    assert code == 0, error
    pairs = {frozenset((l['a'], l['b'])) for l in answer['lines']}
    assert pairs == {frozenset(topic[:2]), frozenset(topic[2:])}, ('one subject links only the pairs that stand out', answer)
    assert sorted(map(sorted, answer['groups'])) == sorted([sorted(topic[:2]), sorted(topic[2:])]), answer
    assert answer['bar'] == 0.85, ('a one-subject garden asks no more than the ceiling', answer)
    # A small garden: a page close to both others links to both, and equal pages always link.
    hub = [garden('save', str(project), 'TEST hub', words=f'TESTvec{v}'.encode())[1]['page']
           for v in ['[1,1,3]', '[1,0,1.5]', '[0,1,1.5]']]
    code, answer, error = garden('related', str(project), 'TEST hub', *fake)
    assert {frozenset((l['a'], l['b'])) for l in answer['lines']} == {frozenset(hub[:2]), frozenset((hub[0], hub[2]))}, \
        ('a few close pages are not lost to the garden\'s spread', answer)
    same = [garden('save', str(project), 'TEST same', words=f'TESTvec{v}'.encode())[1]['page']
            for v in ['[0.9,0.1,0.42]', '[0.9,0.42,0.1]']]
    code, answer, error = garden('related', str(project), 'TEST same', *fake)
    assert len(answer['lines']) == 1, ('two pages above the floor link', answer)

    near = [garden('save', str(project), 'TEST near', words=f'TESTvec{v}'.encode())[1]['page']
            for v in ['[3,0,2]', '[2,1,2]', '[0,0,2]', '[3,0,1]', '[3,0,3]', '[0,3,2]']]
    code, answer, error = garden('related', str(project), 'TEST near', *fake)
    pairs = {frozenset((l['a'], l['b'])) for l in answer['lines']}
    assert pairs == {frozenset((near[a], near[b])) for a, b in [(0, 3), (0, 4), (1, 4)]}, \
        ('a page links only where each is among the other\'s two closest', answer)

    # Only a model on this Mac: any other address refuses before anything is sent.
    sent = len(log.read_text().splitlines())
    for url in ['https://api.example.com', 'http://example.com:11434', 'http://10.0.0.2:11434',
                'http://127.0.0.1:80@example.com', 'http://localhost@example.com:11434',
                'http://localhost.example.com:11434', 'http://[::1].example.com', 'http://127.0.0.1:11434?x']:
        code, _, error = garden('related', str(project), 'TEST pets', '--ollama', url, *fake)
        assert code == 1 and 'only a model on this Mac' in error, (url, error)
    assert len(log.read_text().splitlines()) == sent, 'a refused address sends nothing'
    code, _, error = garden('related', str(project), 'TEST pets', '--ollama', 'http://[::1]:11434', *fake)
    assert code == 0, ('the IPv6 loopback is this Mac too', error)
    assert json.loads(log.read_text().splitlines()[-1])['url'] == 'http://[::1]:11434/api/embed'

    # A model that does not answer says so plainly.
    (root / 'down').touch()
    code, _, error = garden('related', str(project), 'TEST pets', *fake)
    assert code == 1 and 'local model did not answer' in error, error
    code, _, error = garden('read', str(project), 'TEST pets', '--ollama', 'http://127.0.0.1:1')
    assert code == 1 and 'usage' in error, 'the ollama option belongs to related only'

print(json.dumps({'case': 'garden related', 'live_calls': 0}))
