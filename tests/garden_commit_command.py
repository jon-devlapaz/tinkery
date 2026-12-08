"""Each `tinkery garden` command that writes commits what changed under tink-wiki, and only that,
then pushes without waiting. Uses the real binary in a temporary TEST project with a local bare
remote. Nothing reaches the network."""
import json
from pathlib import Path
import tempfile
import time

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-commit-') as directory:
    root = Path(directory)
    (root / 'home').mkdir()
    env = subprocess.environment(home=root / 'home')
    remote, project = root / 'remote.git', root / 'project'

    def git(*args, cwd=None):
        return subprocess.run(['git', *args], cwd=cwd or project, env=env, check=True,
                              capture_output=True, text=True).stdout

    git('init', '-q', '--bare', str(remote), cwd=root)
    git('init', '-q', '-b', 'main', str(project), cwd=root)
    git('config', 'user.email', 'TEST@example.com')
    git('config', 'user.name', 'TEST')
    (project / 'notes.txt').write_text('TEST staged, not the garden\n')
    git('add', 'notes.txt')
    (project / 'loose.txt').write_text('TEST untracked, not the garden\n')

    def garden(*args, words=b''):
        done = subprocess.run([str(BINARY), 'garden', *args], input=words, env=env, capture_output=True, timeout=60)
        assert done.returncode == 0, done.stderr.decode()
        return json.loads(done.stdout)

    # A project that has not opted in commits nothing.
    garden('save', str(project), 'TEST walks', words=b'TEST first, not committed\n')
    assert subprocess.run(['git', 'rev-parse', '--verify', '-q', 'HEAD'], cwd=project, env=env).returncode != 0
    git('config', 'tinkery.autocommit', 'true')

    # Without a remote or a first commit, the keep still lands and commits.
    saved = garden('save', str(project), 'TEST walks', words=b'TEST are cities walkable?\n')
    assert 'commit_failed' not in saved, saved
    assert git('log', '-1', '--format=%s') == 'Gardens: keep a thought in TEST walks\n'
    committed = git('show', '--name-only', '--format=', 'HEAD').split('\n')[:-1]
    assert committed and all(p.startswith('tink-wiki/') for p in committed), committed
    assert git('status', '--porcelain').splitlines() == ['A  notes.txt', '?? loose.txt'], \
        'only tink-wiki is committed; other staged and untracked work stays as it was'

    # With a remote, a write commits and the push reaches it without the command waiting.
    git('remote', 'add', 'origin', str(remote))
    git('push', '-q', '-u', 'origin', 'main')
    page = saved['page']
    note = garden('add', str(project), 'TEST walks', page, words=b'TEST later words\n')
    assert 'commit_failed' not in note, note
    head = git('rev-parse', 'HEAD').strip()
    for _ in range(100):
        if git('rev-parse', 'main', cwd=remote).strip() == head:
            break
        time.sleep(0.05)
    assert git('rev-parse', 'main', cwd=remote).strip() == head, 'the push reached the remote'
    assert not [l for l in git('status', '--porcelain').splitlines() if 'tink-wiki' in l], 'the garden is clean'

    # A read writes nothing and commits nothing; a repeated save commits nothing new.
    garden('read', str(project), 'TEST walks')
    again = garden('save', str(project), 'TEST walks', words=b'TEST are cities walkable?\n')
    assert 'commit_failed' not in again and git('rev-parse', 'HEAD').strip() == head

    # Unpushed work outside the garden keeps the push from running: only garden commits leave.
    git('commit', '-q', '-m', 'TEST unpushed code work')
    pushed = git('rev-parse', 'main', cwd=remote).strip()
    garden('save', str(project), 'TEST walks', words=b'TEST kept while code waits\n')
    time.sleep(1)
    assert git('rev-parse', 'main', cwd=remote).strip() == pushed, 'the code commit did not leave'
    assert git('log', '-1', '--format=%s') == 'Gardens: keep a thought in TEST walks\n', 'the garden still commits'

    # A running marker is never committed.
    marker = project / 'tink-wiki/gardens/TEST walks/thinks' / ('research-' + page.split('-', 1)[1].replace('.md', '.running'))
    marker.write_text('Started: TEST\n')
    garden('forget', str(project), 'TEST walks', page)
    assert not any(p.endswith('.running') for p in git('ls-files').split('\n')), git('ls-files')
    assert git('log', '-1', '--format=%s') == f'Gardens: forget {page} in TEST walks\n'

    # A commit that fails leaves the change on disk and says why.
    git('config', 'core.hooksPath', str(root / 'hooks'))
    (root / 'hooks').mkdir()
    (root / 'hooks/pre-commit').write_text('#!/bin/sh\necho TEST refused >&2\nexit 1\n')
    (root / 'hooks/pre-commit').chmod(0o755)
    other = garden('save', str(project), 'TEST walks', words=b'TEST another thought\n')
    assert other['commit_failed'] and 'commit' in other['commit_failed'], other
    assert (project / 'tink-wiki/gardens/TEST walks/thinks' / other['page']).exists(), 'the words are kept'

print(json.dumps({'case': 'garden commit', 'live_calls': 0}))
