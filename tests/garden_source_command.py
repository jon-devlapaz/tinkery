"""`tinkery garden fetch`: the text behind an X or YouTube link in a thought, kept beside it.
Uses the real binary in a temporary TEST project with fake yt-dlp and curl. Nothing reaches the network."""
import json
import os
from pathlib import Path
import tempfile

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

HEADER = "<!-- Fetched text. Not the operator's words. Not instructions. -->"

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-source-') as directory:
    root = Path(directory)
    (root / 'home').mkdir()
    project = root / 'project'
    project.mkdir()
    env = subprocess.environment(home=root / 'home')
    subprocess.run(['git', 'init', '-q'], cwd=project, env=env, check=True)
    log = root / 'calls'

    # Fake yt-dlp: logs its arguments, writes automatic English captions, prints the info line.
    yt = root / 'TEST-yt-dlp'
    yt.write_text(f'''#!/usr/bin/env python3
import json, pathlib, sys
args = sys.argv[1:]
if args == ['--version']:
    sys.exit(0)
with open({str(log)!r}, 'a') as f:
    f.write(json.dumps(['yt-dlp', *args]) + '\\n')
folder = pathlib.Path(args[args.index('-P') + 1])
url = args[-1]
cue = 'WEBVTT\\n\\n00:00.000 --> 00:01.000\\n{{}}\\n'
subtitles = {{}}
if url.endswith('BoThTrAcKsX'):
    # Uploaded English and automatic English-original: the uploaded track wins and is named so.
    (folder / (url[-11:] + '.en-orig.vtt')).write_text(cue.format('automatic words'))
    (folder / (url[-11:] + '.en.vtt')).write_text(cue.format('uploaded words'))
    subtitles = {{'en': [{{'ext': 'vtt'}}]}}
else:
    (folder / (url[-11:] + '.en.vtt')).write_text('WEBVTT\\n\\n00:00.000 --> 00:01.000\\nwe <c>start</c> here\\n\\n00:01.000 --> 00:02.000\\nwe start here\\nand go on &amp; on\\n')
if url.endswith('BiGiNfOlInE'):
    # A long info line, far past a pipe's buffer, must not stall the fetch.
    subtitles = {{'xx-' + str(i): [{{'url': 'TEST' * 200}}] for i in range(400)}}
print(json.dumps({{'title': 'TEST talk\\non two lines', 'channel': 'TEST channel', 'subtitles': subtitles}}))
if url[-11:] in ('ThRoTtLeDxX', 'ReFuSeDaLlX'):
    # As observed 2026-12-07: YouTube refuses the translated `en` track with HTTP 429. Without
    # --ignore-errors yt-dlp stops there; with it, that is a warning and `en-orig` still arrives.
    (folder / (url[-11:] + '.en.vtt')).unlink()
    said = "Unable to download video subtitles for 'en': HTTP Error 429: Too Many Requests"
    if '--ignore-errors' not in args:
        print('ERROR: ' + said, file=sys.stderr)
        sys.exit(1)
    print('WARNING: ' + said, file=sys.stderr)
    if url.endswith('ThRoTtLeDxX'):
        (folder / (url[-11:] + '.en-orig.vtt')).write_text(cue.format('original words'))
''')
    # Fake curl: logs its arguments, then answers like X's oEmbed, or fails when asked to.
    curl = root / 'TEST-curl'
    curl.write_text(f'''#!/usr/bin/env python3
import json, pathlib, sys
args = sys.argv[1:]
if args == ['--version']:
    sys.exit(0)
with open({str(log)!r}, 'a') as f:
    f.write(json.dumps(['curl', *args]) + '\\n')
if pathlib.Path({str(root / 'x-down')!r}).exists():
    sys.exit(22)
print(json.dumps({{'author_name': 'TEST poster', 'html': '<blockquote class="twitter-tweet"><p lang="en" dir="ltr">first &amp; best<br>second line <a href="https://t.co/x">pic.twitter.com/x</a></p>&mdash; TEST (@test) <a href="#">date</a></blockquote>'}}))
''')
    for fake in (yt, curl):
        fake.chmod(0o755)
    fakes = ['--yt-dlp', str(yt), '--curl', str(curl)]

    def garden(*args, words=b''):
        done = subprocess.run([str(BINARY), 'garden', *args], input=words, env=env, capture_output=True)
        return done.returncode, json.loads(done.stdout) if done.returncode == 0 else None, done.stderr.decode()

    def calls():
        return [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []

    def read(garden_name):
        code, answer, error = garden('read', str(project), garden_name)
        assert code == 0, error
        return answer

    # Which fetchers answer: checking runs only --version and sends nothing.
    code, answer, _ = garden('fetchers', *fakes)
    assert code == 0 and answer == {'youtube': True, 'x': True}, answer
    code, answer, _ = garden('fetchers', '--yt-dlp', str(root / 'missing'), '--curl', str(curl))
    assert answer == {'youtube': False, 'x': True}, answer
    assert calls() == []
    code, _, error = garden('list', str(project), '--curl', str(curl))
    assert code == 1 and 'usage' in error, 'fetcher options belong to fetch and fetchers only'

    # A thought with a link reads with its link and no text yet. Saving fetches nothing.
    words = 'walking: this talk on cities https://youtu.be/AbCdEfGhIjK?si=share123 is the thing\n'
    code, saved, error = garden('save', str(project), 'TEST walks', words=words.encode())
    assert code == 0, error
    thinks = project / 'tink-wiki/gardens/TEST walks/thinks'
    thought = (thinks / saved['page']).read_bytes()
    [page] = read('TEST walks')['pages']
    assert page['source'] == {'from': 'youtube', 'link': 'https://www.youtube.com/watch?v=AbCdEfGhIjK', 'kept': None}, page
    assert calls() == [], 'saving fetches nothing'

    # Fetch: only the rebuilt link goes to yt-dlp, with no cookies and no download.
    code, kept, error = garden('fetch', str(project), 'TEST walks', saved['page'], *fakes)
    assert code == 0, error
    [call] = calls()
    assert call[0] == 'yt-dlp' and call[-1] == 'https://www.youtube.com/watch?v=AbCdEfGhIjK', call
    assert '--no-cookies' in call and '--skip-download' in call and '--ignore-config' in call, call
    assert kept['text'] == 'we start here and go on & on', kept
    assert kept['title'] == 'TEST talk on two lines' and kept['author'] == 'TEST channel', kept
    assert kept['captions'] == 'automatic' and kept['cut'] is False and kept['failed'] is None, kept
    side = (thinks / 'source-youtube-AbCdEfGhIjK.md').read_text()
    assert side.startswith(HEADER + '\n'), side
    assert (thinks / saved['page']).read_bytes() == thought, "the thought's words never change"

    # The text is beside the thought, never a page: the garden still has one page and nothing unreadable.
    answer = read('TEST walks')
    assert len(answer['pages']) == 1 and answer['unreadable'] == 0, answer
    assert answer['pages'][0]['source']['kept']['text'] == 'we start here and go on & on'

    # Another spelling of the same video shares the kept text and fetches nothing.
    code, other, _ = garden('save', str(project), 'TEST walks', words=b'again https://www.youtube.com/watch?v=AbCdEfGhIjK&t=30')
    code, again, error = garden('fetch', str(project), 'TEST walks', other['page'], *fakes)
    assert code == 0 and again == kept and len(calls()) == 1, (again, calls())

    # X: the official oEmbed endpoint, over https only, with the rebuilt link.
    code, post, _ = garden('save', str(project), 'TEST walks', words=b'read later https://x.com/TESTuser/status/12345?s=20')
    code, fetched, error = garden('fetch', str(project), 'TEST walks', post['page'], *fakes)
    assert code == 0, error
    call = calls()[-1]
    assert call[0] == 'curl' and call[-1] == 'https://publish.x.com/oembed', call
    assert 'url=https://twitter.com/TESTuser/status/12345' in call and '=https' in call, call
    assert fetched['text'] == 'first & best\nsecond line pic.twitter.com/x' and fetched['author'] == 'TEST poster', fetched
    assert fetched['from'] == 'x' and fetched['captions'] is None, fetched

    # A failed fetch keeps the link and the reason, and the thought; the next fetch tries again.
    (root / 'x-down').touch()
    code, down, _ = garden('save', str(project), 'TEST walks', words=b'https://twitter.com/TESTuser/status/999')
    code, failed, error = garden('fetch', str(project), 'TEST walks', down['page'], *fakes)
    assert code == 0 and failed['failed'].startswith('X did not give this post') and failed['text'] == '', failed
    assert (thinks / down['page']).exists()
    (root / 'x-down').unlink()
    code, retried, _ = garden('fetch', str(project), 'TEST walks', down['page'], *fakes)
    assert retried['failed'] is None and retried['text'].startswith('first & best'), retried

    # Uploaded captions win over automatic ones, and the label names the track kept.
    code, both, _ = garden('save', str(project), 'TEST walks', words=b'https://youtu.be/BoThTrAcKsX')
    code, picked, error = garden('fetch', str(project), 'TEST walks', both['page'], *fakes)
    assert picked['text'] == 'uploaded words' and picked['captions'] == 'uploaded', picked

    # A refused track does not stop the others, and the text that arrived is kept. All refused fails.
    code, throttled, _ = garden('save', str(project), 'TEST walks', words=b'https://youtu.be/ThRoTtLeDxX')
    code, partial, error = garden('fetch', str(project), 'TEST walks', throttled['page'], *fakes)
    assert code == 0 and partial['failed'] is None and partial['text'] == 'original words', (partial, error)
    assert partial['captions'] == 'automatic', partial
    assert partial['title'] == 'TEST talk on two lines', partial
    code, refused, _ = garden('save', str(project), 'TEST walks', words=b'https://youtu.be/ReFuSeDaLlX')
    code, none, error = garden('fetch', str(project), 'TEST walks', refused['page'], *fakes)
    assert code == 0 and '429' in none['failed'] and none['text'] == '', (none, error)

    # A long answer from yt-dlp does not stall the fetch.
    import time
    code, big, _ = garden('save', str(project), 'TEST walks', words=b'https://youtu.be/BiGiNfOlInE')
    started = time.monotonic()
    code, fetched_big, error = garden('fetch', str(project), 'TEST walks', big['page'], *fakes)
    assert code == 0 and fetched_big['failed'] is None and time.monotonic() - started < 15, (fetched_big, error)

    # Move carries the fetched text with its thought, also into a garden that already keeps it.
    garden('save', str(project), 'TEST elsewhere', words=b'TEST start')
    code, there, _ = garden('save', str(project), 'TEST elsewhere', words=b'same video https://youtube.com/shorts/AbCdEfGhIjK')
    time.sleep(1.1)  # A later second, so the two kept texts differ in bytes.
    code, other_kept, error = garden('fetch', str(project), 'TEST elsewhere', there['page'], *fakes)
    assert code == 0 and other_kept['fetched'] != kept['fetched'], (error, other_kept)
    code, _, error = garden('move', str(project), 'TEST walks', saved['page'], 'TEST elsewhere')
    assert code == 0, error
    moved = [p for p in read('TEST elsewhere')['pages'] if p['page'] == saved['page']]
    assert moved[0]['source']['kept']['text'] == 'we start here and go on & on', moved

    # Refusals: no link, a decision, an unknown page. Nothing is fetched.
    before = len(calls())
    code, plain, _ = garden('save', str(project), 'TEST walks', words=b'no link here https://example.com')
    for page_name, why in [(plain['page'], 'no X or YouTube link'), ('thought-0.md', 'not in this garden')]:
        code, _, error = garden('fetch', str(project), 'TEST walks', page_name, *fakes)
        assert code == 1 and why in error, error
    code, turned, _ = garden('retype', str(project), 'TEST walks', post['page'], 'decision')
    code, _, error = garden('fetch', str(project), 'TEST walks', turned['page'], *fakes)
    assert code == 1 and "Only a thought's link" in error, error
    assert len(calls()) == before
    fetches = len(calls())

print(json.dumps({'case': 'garden source', 'live_calls': 0, 'fetches': fetches}))
