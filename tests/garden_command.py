"""`tinkery garden`: list, read and save thoughts as JSON, for a surface other than the terminal.
Uses the real binary in a temporary TEST project. No provider and no model calls."""
import json
import re
from pathlib import Path
import tempfile

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

# Emoji, CRLF, a tab, trailing spaces and a trailing newline: every byte must survive.
WORDS = 'Keep this 🌱 exactly\r\n\tindented  \nlast line  \n'.encode()

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-garden-') as directory:
    root = Path(directory)
    (root / 'home').mkdir()
    project = root / 'project'
    project.mkdir()
    env = subprocess.environment(home=root / 'home')
    subprocess.run(['git', 'init', '-q'], cwd=project, env=env, check=True)

    def garden(*args, words=b''):
        done = subprocess.run([str(BINARY), 'garden', *args], input=words, env=env,
                              capture_output=True)
        answer = json.loads(done.stdout) if done.returncode == 0 else None
        return done.returncode, answer, done.stderr.decode()

    def pages():
        return sorted(p.relative_to(project) for p in project.rglob('*.md'))

    # A read creates nothing, even the wiki.
    code, answer, _ = garden('list', str(project))
    assert code == 0 and answer == {'gardens': [], 'unreadable': 0, 'last': None}, answer
    code, answer, _ = garden('read', str(project), 'TEST ideas')
    assert code == 0 and answer['pages'] == [], answer
    assert not (project / 'tink-wiki').exists()

    # A save files the exact bytes under the heading and saved stamp the terminal writes.
    code, answer, _ = garden('save', str(project), 'TEST ideas', words=WORDS)
    assert code == 0 and answer['created'] is True and answer['garden'] == 'TEST ideas', answer
    page = project / 'tink-wiki/gardens/TEST ideas/thinks' / answer['page']
    on_disk = page.read_bytes()
    heading, stamp, body = on_disk.split(b'\n\n', 2)
    assert heading == b'# Thought' and stamp.startswith(b'<!-- tinkery-saved '), on_disk
    assert body == WORDS, (body, WORDS)

    # The reader Tend uses returns the same words, and the garden is listed and last.
    code, answer, _ = garden('read', str(project), 'TEST ideas')
    assert code == 0 and len(answer['pages']) == 1, answer
    assert answer['pages'][0]['kind'] == 'thought'
    assert answer['pages'][0]['words'].encode() == WORDS
    assert re.fullmatch(r'\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ', answer['pages'][0]['saved']), answer
    code, answer, _ = garden('list', str(project))
    assert answer == {'gardens': ['TEST ideas'], 'unreadable': 0, 'last': 'TEST ideas'}, answer

    # The same words again keep the first page unchanged.
    code, answer, _ = garden('save', str(project), 'TEST ideas', words=WORDS)
    assert code == 0 and answer['created'] is False, answer
    assert page.read_bytes() == on_disk
    assert len(pages()) == 1, pages()

    # Refusals say why, and save nothing.
    for args, words, reason in [
        (('save', str(project), 'TEST ideas'), b'', 'Write a thought of 1 to 131072 bytes'),
        (('save', str(project), 'TEST ideas'), b'\xff\xfe', 'not UTF-8'),
        (('save', str(project), '../escape'), b'words', 'Use a garden name'),
        (('save', str(project), '.hidden'), b'words', 'Use a garden name'),
        (('save', str(root / 'home'), 'TEST ideas'), b'words', 'not inside a Git project'),
        (('save', str(project)), b'words', 'usage: tinkery garden'),
        (('save', str(project), 'TEST ideas'), b'x' * (128 * 1024 + 1), 'Write a thought of 1 to 131072 bytes'),
    ]:
        code, answer, error = garden(*args, words=words)
        assert code == 1 and reason in error, (args, code, error)
        # One plain line another surface can show as written: no debug quoting.
        assert error.startswith('Tinkery refused: ') and error.count('\n') == 1, error
    # Garden takes no options: not a value option, not a flag.
    for before in (['--no-color'], ['--record-root', str(root / 'records')]):
        done = subprocess.run([str(BINARY), *before, 'garden', 'list', str(project)], env=env,
                              capture_output=True, text=True)
        assert done.returncode != 0 and 'garden takes no options before it' in done.stderr, done
    assert len(pages()) == 1, pages()
    assert not (root / 'home/.local').exists()

print(json.dumps({'case': 'garden command', 'live_calls': 0}))
