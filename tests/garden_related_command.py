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
import json, pathlib, sys
args = sys.argv[1:]
body = json.loads(pathlib.Path(args[args.index('--data-binary') + 1][1:]).read_text())
with open({str(log)!r}, 'a') as f:
    f.write(json.dumps({{'url': args[-1], 'body': body, 'args': args}}) + '\\n')
if pathlib.Path({str(root / 'down')!r}).exists():
    print('curl: (7) Failed to connect', file=sys.stderr)
    sys.exit(7)
axes = ['TESTcat', 'TESTdog', 'TESTrent']
vec = lambda t: [1.0 if a in t else 0.05 for a in axes]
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

    # Only a model on this Mac: any other address refuses before anything is sent.
    for url in ['https://api.example.com', 'http://example.com:11434', 'http://10.0.0.2:11434',
                'http://127.0.0.1:80@example.com', 'http://localhost@example.com:11434',
                'http://localhost.example.com:11434', 'http://[::1].example.com', 'http://127.0.0.1:11434?x']:
        code, _, error = garden('related', str(project), 'TEST pets', '--ollama', url, *fake)
        assert code == 1 and 'only a model on this Mac' in error, (url, error)
    assert len(log.read_text().splitlines()) == 1, 'a refused address sends nothing'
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
