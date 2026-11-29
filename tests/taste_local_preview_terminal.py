"""Checked local Taste results: actual Git and PTY, fake API/opener/server, zero providers."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import sys
import tempfile
import time
import test_launch as subprocess
from taste_preview_terminal import SERVER, alive, process_state
from taste_terminal import FAKE, REPO, confirmed_seed, fixture, tree
from terminal_process import wait_deadline, TerminalProcess, wait_output


def journey(width=100, height=30, mono=False, forwarded=True, case='ready'):
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-local-preview-') as directory:
        base = Path(directory).resolve()
        repo = base / 'TEST-source'
        repo.mkdir()
        checkout = base / 'TEST-intake' if forwarded else repo
        scripts = checkout / '_system/scripts'
        scripts.mkdir(parents=True)
        slug = 'test-result' if case == 'worker-pending' else 'TEST-result'
        adapter = FAKE
        if case == 'worker-pending':
            # Exercise the installed label writer for F2. Status is the only synthetic input.
            adapter = ("import os, sys\nfrom pathlib import Path\n"
                       "if sys.argv[1] in ('new', 'label'):\n"
                       "    os.execv(sys.executable, [sys.executable, '-I', str(Path(__file__).with_name('label-runtime.py')), *sys.argv[1:]])\n") + FAKE
            actual = repo / '_system/scripts'
            actual.mkdir(parents=True, exist_ok=True)
            (actual / 'sdlc.py').write_text(adapter)
            shutil.copyfile(REPO / '_system/scripts/sdlc.py', actual / 'label-runtime.py')
            (repo / '_shared').mkdir()
            shutil.copyfile(REPO / '_shared/brief-template.md', repo / '_shared/brief-template.md')
        (scripts / 'sdlc.py').write_text(adapter)
        helpers = base / 'bin'
        helpers.mkdir()
        (helpers / 'python3').symlink_to(sys.executable)
        gh_called = base / 'gh-called'
        (helpers / 'gh').write_text(f'#!{sys.executable}\nfrom pathlib import Path\n'
                                   f'Path({str(gh_called)!r}).touch()\nraise SystemExit(1)\n')
        (helpers / 'gh').chmod(0o755)
        opened, started = base / 'opened', base / 'started'
        for name in ['open', 'xdg-open']:
            path = helpers / name
            path.write_text(f'#!{sys.executable}\nfrom pathlib import Path\nimport sys\n'
                            f'Path({str(opened)!r}).write_text(sys.argv[1])\n')
            path.chmod(0o755)
        env = subprocess.environment({**os.environ, 'HOME': str(base / 'HOME'), 'TERM': 'xterm-256color',
                                      'PATH': f'{helpers}:{os.environ["PATH"]}',
                                      'TINKERY_NODE': '/tinkery-TEST-no-node'}, home=base / 'HOME')
        env.pop('NO_COLOR', None)
        if mono:
            env['NO_COLOR'] = '1'
        env.update(TEST_TASTE_STATE=str(base / 'state.json'), TEST_TASTE_CALLS=str(base / 'calls'),
                   TEST_TASTE_PID=str(base / 'pid'), TEST_PREVIEW_STARTED=str(started),
                   TEST_PREVIEW_EVENTS=str(base / 'http-events'), TEST_PREVIEW_RESPONSE_DELAY='0')

        def git(*args):
            return subprocess.check_output([shutil.which('git'), *args], cwd=repo, env=env).decode().strip()

        git('init', '-q')
        git('config', 'user.name', 'TEST')
        git('config', 'user.email', 'TEST@example.invalid')
        with socket.socket() as sock:
            sock.bind(('127.0.0.1', 0))
            port = sock.getsockname()[1]
        spec = {'command': f'exec python3 preview.py {port}', 'url': f'http://127.0.0.1:{port}/'}
        (repo / 'tinkery.preview').write_text(json.dumps(spec) + '\n')
        (repo / 'preview.py').write_text(SERVER)
        (repo / 'marker').write_text('exact checked result')
        (repo / 'AGENTS.md').write_text('TEST authored instructions\n')
        if case == 'worker-pending':
            subprocess.run([sys.executable, '_system/scripts/sdlc.py', 'new', slug], cwd=repo, env=env,
                           check=True, capture_output=True)
            (repo / 'runs' / slug / 'seed-checks.json').write_text(json.dumps({'schema': 1, 'items': [
                {'id': 'seed-2', 'statement': 'Unapproved words in the candidate.'},
                {'id': 'seed-4', 'statement': 'Judge the original atlas.'}]}))
        git('add', '.')
        git('commit', '-qm', 'TEST checked source')
        head = git('rev-parse', 'HEAD')
        # Later evidence is not source. The receipt still names the checked commit.
        evidence = repo / 'runs' / slug / 'extra.log'
        evidence.parent.mkdir(parents=True, exist_ok=True)
        evidence.write_text('TEST later run evidence')
        git('add', 'runs')
        git('commit', '-qm', 'TEST evidence-only commit')
        evidence.write_text('TEST normal uncommitted run evidence')
        seed = confirmed_seed(base)
        state = fixture({'source': str(seed), 'path': 'runs/TEST-result/seed-contract.md',
                         'sha256': hashlib.sha256(seed.read_bytes()).hexdigest()})
        run = state['detail']['run']
        if case == 'worker-pending':
            meta = json.loads((repo / 'runs' / slug / 'run.json').read_text())
            run['checklist'][1]['verify'] = 'Inspect the original shelf line.'
            for item in [run, state['list']['runs'][0]]:
                item.update(slug=slug, run_id=meta['run_id'])
        recorded_pr = run['pr']
        run.update(pr=None, closure=None, gates=[{'stage': 3, 'status': 'approved'}])
        run['verification']['candidate']['head'] = head
        if forwarded:
            run['checkout'] = str(repo)
        if case.startswith('worker-'):
            # The working checkout now contains another commit and a later uncommitted edit.
            # The worker receipt remains the only source of proof for the reviewed commit.
            (repo / 'marker').write_text('TEST later commit')
            git('add', 'marker')
            git('commit', '-qm', 'TEST subsequent source')
            (repo / 'marker').write_text('TEST unchecked working copy')
            later = git('rev-parse', 'HEAD')
            proof = {'state': 'awaiting-attestation', 'commit': head, 'checkout': str(repo),
                     'log': f'runs/{slug}/steps/build-candidates/{head}/test-log.md',
                     'receipt': {'result': 'awaiting-attestation', 'candidate': {'head': head},
                                 'log': 'c' * 64, 'pending_attestations': ['seed-2', 'seed-4'],
                                 'seed_checks': {'seed-1': 'proven', 'seed-2': 'pending', 'seed-4': 'pending'}}}
            run['steps'] = [{'name': 'build', 'state': 'stopped', 'stopped_by': 'cap',
                             'verify_worker_commit': True, 'candidate_verification': proof}]
            # An unrelated live receipt must never be substituted for this worker's proof.
            run['verification']['candidate']['head'] = later
            if case.startswith('worker-pr-'):
                run['pr'] = recorded_pr
                state['pr']['headRefOid'] = later if case == 'worker-pr-different' else head
                (helpers / 'gh').write_text(f'#!{sys.executable}\n' + FAKE)
            elif case == 'worker-latest-failed':
                run['steps'].append({'name': 'build-2', 'state': 'completed',
                                     'verify_worker_commit': True, 'candidate_verification': {'state': 'failed', 'commit': later,
                                                                'reason': 'TEST failing command'}})
            elif case == 'worker-unreadable':
                run['steps'].append({'name': 'build-2', 'state': 'unreadable'})
            elif case == 'worker-missing-proof':
                run['steps'].append({'name': 'build-2', 'state': 'completed', 'verify_worker_commit': True})
            elif case == 'worker-ungranted':
                del run['steps'][0]['verify_worker_commit']
            elif case == 'worker-wrong-receipt':
                proof['receipt']['candidate']['head'] = later
        elif case in ('missing', 'failed', 'stale'):
            run['verification_status'] = 'not-run' if case == 'missing' else case
            if case == 'missing':
                run['verification'] = None
        elif case.startswith('awaiting'):
            run['verification_status'] = 'awaiting-attestation'
            run['verification'].update(result='awaiting-attestation', passed=False,
                                       pending_attestations=['seed-2', 'seed-4'])
            for item in run['checklist']:
                if not item['automatic']:
                    item.update(status='pending', mark=None)
            if case == 'awaiting-invalid-ids':
                run['verification']['pending_attestations'] = [None]
        elif case == 'person-failed':
            run['verification_status'] = 'failed'
            run['verification'].update(result='failed', passed=False, candidate=None,
                                       error='Checklist failed: seed-2')
            run['checklist'][1].update(status='failed', mark={'evidence': 'TEST person rejected'})
        elif case == 'unknown':
            run['verification_status'] = 'TEST-unknown'
        elif case == 'pending-human':
            # tink-sdlc's receipt after machine checks pass and a seed judgment awaits a person (#787):
            # no candidate, and automatic items read pending because the receipt is not current.
            run['verification_status'] = 'failed'
            run['verification'] = {'result': 'failed', 'passed': False, 'candidate': None, 'log': None,
                                   'error': "Checklist incomplete: seed-2 (mark it with --reviewer 'REVIEWER' "
                                            "--source 'SOURCE')"}
            for item in run['checklist']:
                item.update(status='pending', mark=None)
        elif case == 'dirty':
            (repo / 'marker').write_text('TEST checked but not committed')
        elif case in ('generated-rules', 'agents-edit', 'agents-edit-with-rules'):
            # The worker launcher writes tink-sdlc's rules block; tink-sdlc excludes it from the candidate.
            authored = 'TEST edited instructions\n' if case != 'generated-rules' else 'TEST authored instructions\n'
            rules = '' if case == 'agents-edit' else ('\n<!-- tink:rules begin skillset=TEST-skillset -->\n'
                                                      'TEST generated rules\n<!-- tink:rules end -->\n')
            (repo / 'AGENTS.md').write_text(authored + rules)
        elif case == 'untracked':
            (repo / 'new-source.js').write_text('TEST uncommitted source')
        elif case == 'malformed-pr':
            run['pr'] = {'url': 'https://invalid.example/pull/1'}
        elif case == 'missing-head':
            run['verification']['candidate']['head'] = 'not-a-commit'
        statefile = base / 'state.json'
        statefile.write_text(json.dumps(state))
        original = tree(repo)
        operator = 'human' if case in ('worker-pending', 'worker-pr-different') else 'agent'
        terminal = TerminalProcess([str(REPO / 'target/debug/tinkery'), '--operator', operator, '--home',
                                    '--sdlc-root', str(checkout), '--seed-session-root', str(base / 'TEST-sessions')],
                                   cwd=base, env=env, width=width, height=height)
        screen, process = terminal.screen, terminal.process

        def wait(predicate, seconds=12):
            for code in wait_output(terminal.master, process, screen.feed, wait_deadline(seconds)):
                if predicate() and not screen.synchronized:
                    return
                assert code is None, screen.text()
            raise AssertionError(screen.text())

        def send(key, expected):
            os.write(terminal.master, key)
            wait(lambda: expected in screen.text())

        def stopped(record):
            wait(lambda: process_state(record['pid'], env) is None and not alive(record['child'], env))
            assert not Path(record['cwd']).exists(), 'temporary checkout was not removed'

        try:
            wait(lambda: '1  think' in screen.text())
            send(b'6', 'Press r to read results')
            assert not started.exists() and not opened.exists()
            if case in ('unknown', 'awaiting-invalid-ids'):
                send(b'r', 'Unknown run verification state' if case == 'unknown' else 'pending_attestations')
                os.write(terminal.master, b'v')
                time.sleep(.1)
                assert not started.exists() and not opened.exists(), 'unknown/invalid run launched preview'
                return
            send(b'r', 'TEST café')
            send(b'\r', 'e details')
            refusals = {
                'missing': 'current passed verification', 'failed': 'current passed verification',
                'pending-human': 'current passed verification',
                'person-failed': 'current passed verification',
                'stale': 'current passed verification', 'dirty': 'source differs',
                'agents-edit': 'source differs', 'agents-edit-with-rules': 'source differs',
                'untracked': 'source has uncommitted files', 'malformed-pr': 'invalid PR URL',
                'missing-head': 'commit is unknown', 'worker-latest-failed': 'Worker verification failed.',
                'worker-wrong-receipt': 'receipt differs from its result or commit',
                'worker-missing-proof': 'verification is missing from this step',
                'worker-ungranted': 'no worker verification authorization',
                'worker-unreadable': 'newest worker step is unreadable',
                'worker-pr-different': 'PR head does not match the checked worker commit',
            }
            if case in refusals:
                assert refusals[case] in screen.text(), 'refusal-' + case + ': ' + screen.text()
                if case == 'worker-pr-different':
                    assert 'w write verdict' not in screen.text() and 'Is this good?' not in screen.text()
                    send(b'w', 'No checked worker commit is available for a verdict.')
                    assert 'Signed as' not in screen.text()
                if case == 'pending-human':
                    # The loop: inspection needs a pass, the pass needs this person's judgment.
                    assert 'Only a human can record the verdict.' in screen.text(), screen.text()
                send(b'v', refusals[case])
                assert not started.exists() and not opened.exists()
                return
            if case == 'worker-pr-matching':
                assert 'TEST clinic allocation comparison' in screen.text() and 'o open PR' in screen.text(), screen.text()
                assert 'seed-2, seed-4' in screen.text(), screen.text()
                os.write(terminal.master, b'v')
                wait(started.exists)
                record = json.loads(started.read_text())
                assert record['marker'] == 'exact checked result'
                send(b'\x1b', 'Preview stopped.')
                stopped(record)
                state['pr']['headRefOid'] = later
                statefile.write_text(json.dumps(state))
                started.unlink()
                send(b'v', 'PR head differs from the checked worker commit')
                assert not started.exists()
                return
            pending = case.startswith(('awaiting', 'worker-'))
            label = 'Unaccepted candidate' if pending else 'Local checked result'
            assert label in screen.text(), 'candidate-label: ' + screen.text()
            assert 'v runs' in screen.text(), 'preview-offer: ' + screen.text()
            if case.startswith('worker-'):
                assert 'Later checkout edits are unchecked' in screen.text(), screen.text()
            if pending:
                shown = ' '.join(screen.text().split())
                assert 'Pending judgments: seed-2, seed-4.' in shown, 'pending-ids: ' + shown
                assert 'Only a person can record them in tink-sdlc.' in shown, 'human-only: ' + shown
            if case == 'worker-pending':
                assert 'Inspect the original shelf line.' in screen.text(), screen.text()
                assert 'Unapproved words' not in screen.text(), screen.text()
                send(b'w', 'Signed as TEST.')
                send(b'1', '1 pass')
                send(b'Checked the shelf.', 'Checked the shelf.')
                send(b'\x1bOQ', 'Saved your label.')
                labels = repo / 'runs' / slug / 'labels.jsonl'
                [verdict] = [json.loads(line) for line in labels.read_text().splitlines()]
                assert verdict['source'] == f'taste@{head}' and verdict['kind'] == 'accepted', verdict
                assert verdict['words'] == 'Checked the shelf.' and head != later
                run['labels'] = {'count': 1, 'kinds': {'accepted': 1, 'rejected': 0}}
                statefile.write_text(json.dumps(state))
                send(b'r', 'Reading results from the named checkout')
                wait(lambda: label in screen.text() or 'TEST café' in screen.text())
                if label not in screen.text():
                    send(b'\r', label)
                assert len(labels.read_text().splitlines()) == 1
                original = tree(repo)  # the explicit verdict is the only expected save
            assert 'o open PR' not in screen.text()
            send(b'o', 'This local result has no PR')
            send(b'a', 'This local result has no PR')
            send(b'?', "v runs the project's preview")
            assert 'o opens the PR' not in screen.text() and 'a/c copy' not in screen.text()
            os.write(terminal.master, b'v')
            time.sleep(.08)
            assert not started.exists(), 'help executed the preview'
            send(b'\x1b', label)
            assert not started.exists() and not opened.exists(), 'navigation or copy executed the preview'
            if case in ('changed-run', 'changed-candidate', 'changed-declaration', 'changed-source', 'stale-before-v',
                        'awaiting-stale-before-v'):
                if case == 'changed-run':
                    run['run_id'] = '00000000-0000-4000-8000-000000000999'
                elif case in ('stale-before-v', 'awaiting-stale-before-v'):
                    run['verification_status'] = 'stale'
                elif case == 'changed-source':
                    (repo / 'marker').write_text('TEST changed after reading')
                else:
                    (repo / ('tinkery.preview' if case == 'changed-declaration' else 'marker')).write_text(
                        json.dumps({**spec, 'command': 'echo TEST changed command'}) if case == 'changed-declaration'
                        else 'TEST another checked candidate')
                    git('add', '.')
                    git('commit', '-qm', 'TEST changed candidate after reading')
                    run['verification']['candidate']['head'] = git('rev-parse', 'HEAD')
                statefile.write_text(json.dumps(state))
                os.write(terminal.master, b'v')
                wait(lambda: 'Preview stopped:' in screen.text() or started.exists())
                assert not started.exists() and not opened.exists(), 'stale reading executed a command'
                assert any(s in screen.text() for s in ['changed since reading', 'source differs', 'current passed verification']), screen.text()
                return
            if case == 'worker-step-changed':
                run['steps'].append({'name': 'build-2', 'state': 'active',
                                     'verify_worker_commit': True, 'candidate_verification': {'state': 'waiting'}})
                statefile.write_text(json.dumps(state))
                send(b'v', 'Waiting for a worker commit.')
                assert not started.exists() and not opened.exists(), 'preview from a superseded step'
                return
            listener = None
            if case == 'occupied-port':
                listener = socket.socket()
                listener.bind(('127.0.0.1', port))
                listener.listen(1)
            try:
                os.write(terminal.master, b'v')
                if listener:
                    wait(lambda: 'port is already in use' in screen.text())
                    assert not started.exists() and not opened.exists()
                    return
                wait(started.exists)
                record = json.loads(started.read_text())
                assert record['marker'] == 'exact checked result', record
                assert record['cwd'] not in [str(repo), str(checkout)]
                assert not opened.exists(), 'browser opened before HTTP readiness'
                wait(lambda: opened.exists() and 'sent http' in screen.text(), seconds=35)
                assert opened.read_text() == spec['url']
                send(b'\x1b', 'Preview stopped.')
                stopped(record)
                started.unlink()
                opened.unlink()
                os.write(terminal.master, b'v')
                wait(started.exists)
                record = json.loads(started.read_text())
                send(b'\x1b[21~', '1  think')
                stopped(record)
                assert tree(repo) == original, 'preview changed its source checkout'
            finally:
                if listener:
                    listener.close()
        finally:
            # An orderly leave exercises product ownership even after an assertion fails.
            if process.poll() is None:
                os.write(terminal.master, b'\x1b[21~')
                for _ in wait_output(terminal.master, process, screen.feed, time.monotonic() + .4,
                                     report=False):
                    pass
            terminal.close()
            assert not gh_called.exists(), 'local result or malformed PR called GitHub'
        print(json.dumps({'journey': 'Taste local verified preview', 'size': [width, height],
                          'mono': mono, 'forwarded': forwarded, 'case': case, 'provider_calls': 0}))


if __name__ == '__main__':
    for width, height in [(100, 30), (80, 24)]:
        for mono in [False, True]:
            journey(width, height, mono, forwarded=mono)
    for case in ['missing', 'failed', 'pending-human', 'stale', 'dirty', 'untracked', 'malformed-pr', 'missing-head',
                 'generated-rules', 'agents-edit', 'agents-edit-with-rules',
                 'changed-run', 'changed-candidate', 'changed-declaration', 'changed-source',
                 'stale-before-v', 'occupied-port', 'worker-pending', 'worker-latest-failed',
                 'worker-wrong-receipt', 'worker-step-changed', 'worker-missing-proof', 'worker-ungranted', 'worker-unreadable',
                 'worker-pr-matching', 'worker-pr-different']:
        journey(case=case)
    print('PASS 30 local-preview journeys; no provider or GitHub calls')
