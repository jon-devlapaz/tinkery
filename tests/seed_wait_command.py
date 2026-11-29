"""`tinkery seed wait` (#1059): one read-only command that blocks until the driving agent is
needed, then prints one JSON result. A fake SDLC and a stub Pi; no provider, no model calls."""
import json
import os
from pathlib import Path
import tempfile
import threading
import time

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
ENV = subprocess.environment()
if not os.environ.get('TINKERY_TEST_SEED_FIXTURE'):
    if not (REPO / 'target/debug/tinkery').is_file() or not (REPO / 'target/debug/examples/seed_fixture').is_file():
        subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery',
                        '--example', 'seed_fixture'], cwd=REPO, env=ENV, check=True)
    os.environ['TINKERY_TEST_SEED_FIXTURE'] = str(REPO / 'target/debug/examples/seed_fixture')

from worker_terminal import Fixture
from worker_relay_authorization_terminal import authorization
from worker_start_command import command as start
from seed_command import QUESTION, SEED, Run


def wait(fixture, seconds=30):
    result = subprocess.run(
        [str(REPO / 'target/debug/tinkery'), '--sdlc-root', str(fixture.project),
         '--wait-seconds', str(seconds), 'seed', 'wait', str(fixture.session)],
        cwd=fixture.project, env=fixture.env, capture_output=True, text=True, timeout=seconds + 30)
    assert result.returncode in (0, 2), result
    return result.returncode, json.loads(result.stdout)


def later(change, seconds=3):
    """Change the fake SDLC's state once a wait has begun, as a worker or verify would."""
    timer = threading.Timer(seconds, change)
    timer.start()
    return timer


def files(folder):
    return {str(p): p.read_bytes() for p in folder.rglob('*') if p.is_file() and p.name != '.writer.lock'}


def worker_events():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-wait-') as directory:
        fixture = Fixture(Path(directory).resolve())
        session = files(fixture.session)
        code, result = wait(fixture)
        assert (code, result['event'], result['run']) == (0, 'confirmed', None), result
        assert 'seed start' in result['next'], result
        assert start(fixture, authorization(fixture, 'matching')).returncode == 0
        before = len(fixture.mutations())

        # The fake worker's turn has ended: the agent is needed now, with no wait.
        code, result = wait(fixture)
        assert (code, result['event'], result['run']) == (0, 'worker-finished', 'test-worker'), result
        assert result['waited_seconds'] < 2 and 'TEST inspect the worker report' in result['next'], result

        def running(state):
            state['turn'] = 'not-ended'
        fixture.change(running)
        code, result = wait(fixture, seconds=2)
        assert (code, result['event'], result['worker']) == (2, 'timeout', 'running'), result

        later(lambda: fixture.change(lambda state: state.update(turn='ended')))
        code, result = wait(fixture)
        assert (code, result['event']) == (0, 'worker-finished'), result
        assert result['waited_seconds'] >= 2, result

        fixture.change(running)
        later(lambda: fixture.change(lambda state: state['step'].update(state='stopped', stopped_by='cap')))
        code, result = wait(fixture)
        assert (code, result['event'], result['worker']) == (0, 'cap', 'stopped by response cap'), result

        def verifying(state):
            state['step'].update(state='completed')
            state['step'].pop('stopped_by')
            state['run']['verification_status'] = 'running'
        fixture.change(verifying)
        later(lambda: fixture.change(lambda state: state['run'].update(verification_status='failed')))
        code, result = wait(fixture)
        assert (code, result['event'], result['verification']) == (0, 'check-failed', 'failed'), result

        fixture.change(lambda state: state['run'].update(verification_status='running'))
        later(lambda: fixture.change(lambda state: state['run'].update(verification_status='current')))
        code, result = wait(fixture)
        assert (code, result['event']) == (0, 'verified'), result

        def attestation(state):
            state['run'].update(verification_status='awaiting-attestation')
            state['run']['verification'] = {'passed': False, 'result': 'awaiting-attestation',
                                            'pending_attestations': ['seed-1']}
        fixture.change(attestation)
        assert wait(fixture)[1]['event'] == 'decision'
        fixture.change(lambda state: state['run'].update(verification_status='not-run'))
        assert wait(fixture)[1]['event'] == 'worker-completed'
        fixture.change(lambda state: state['step'].update(state='uncertain'))
        code, result = wait(fixture)
        assert (result['event'], result['worker']) == ('inspect', 'launch uncertain; inspect before starting another'), result

        # A confirmed Tink without --sdlc-root cannot tell a started run from none, so it refuses.
        result = subprocess.run([str(REPO / 'target/debug/tinkery'), 'seed', 'wait', str(fixture.session)],
                                cwd=fixture.project, env=fixture.env, capture_output=True, text=True, timeout=30)
        assert result.returncode == 1 and 'Pass --sdlc-root' in result.stderr and not result.stdout, result

        assert len(fixture.mutations()) == before, 'seed wait changed the run'
        assert files(fixture.session) == session, 'seed wait changed the session'
        assert not (fixture.root / 'unexpected-provider').exists()
    print('PASS seed wait returns on each worker, cap and verify event, and times out with exit 2')


def stopped_worker_verification():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-wait-submitted-') as directory:
        fixture = Fixture(Path(directory).resolve())
        fixture.change(lambda state: state.update(capabilities=['verify-worker-commit']))
        assert start(fixture, None, operator='human', verify=True).returncode == 0
        head = 'a' * 40
        def checking(state):
            state['step'].update(state='stopped', stopped_by='cap')
            state['candidate'] = {'state': 'running', 'commit': head}
        fixture.change(checking)
        mutations = fixture.mutations()
        assert wait(fixture, seconds=0)[1]['event'] == 'timeout'
        fixture.change(lambda state: state.update(candidate={
            'state': 'failed', 'commit': head, 'reason': 'TEST browser check failed'}))
        _, result = wait(fixture, seconds=0)
        assert result['event'] == 'check-failed' and result['worker'] == 'stopped by response cap', result
        assert result['worker_commit']['commit'] == head and result['worker_commit']['state'] == 'failed', result
        assert 'TEST browser check failed' in result['next'] and fixture.mutations() == mutations
    print('PASS seed wait reads the submitted commit after a cap, preserving the stop and failed check')


def shape_events():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-wait-shape-') as directory:
        run = Run(directory, [QUESTION, SEED])
        session = run.ok('new', 'goal.txt', 'TEST issue 1059', drafting=False).strip()
        env = subprocess.environment({**os.environ, 'TINKERY_TEST_DIR': str(run.cwd)})
        waiting = subprocess.Popen([str(REPO / 'target/debug/tinkery'), '--wait-seconds', '30', 'seed', 'wait',
                                    session], cwd=run.cwd, env=env, stdout=subprocess.PIPE, text=True)
        time.sleep(3)
        assert waiting.poll() is None, 'seed wait returned before the Shape step'
        assert json.loads(run.ok('step', session, 'look'))['now']['stage'] == 'question'
        out, _ = waiting.communicate(timeout=30)
        result = json.loads(out)
        assert (waiting.returncode, result['event']) == (0, 'decision'), result
        assert result['current_question'] == 'probe-real-sample', result
        assert run.calls() == [], 'seed wait or the look reached the stub model'

        def now(*args):
            result = run.seed('wait', session, drafting=False, options=['--wait-seconds', '30', *args])
            return result.returncode, json.loads(result.stdout or '{}'), result.stderr.decode()
        # A question already due needs the agent now.
        code, result, _ = now()
        assert (code, result['event'], result['waited_seconds']) == (0, 'decision', 0), result
        for answer in ('TEST eval: no sample', 'TEST nobody asked; build it to learn', 'skip'):
            run.ok('step', session, 'answer', answer)
        draft = json.loads(run.ok('step', session, 'delegate'))['now']
        code, result, _ = now()
        assert (code, result['event']) == (0, 'draft'), result
        run.ok('step', session, 'confirm', draft['sha256'], drafting=False)
        code, _, stderr = now()
        assert code == 1 and 'Pass --sdlc-root' in stderr, stderr
    print('PASS seed wait returns for a Shape step elsewhere, a due question and a draft')


def refusals():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-wait-refused-') as directory:
        folder = Path(directory)
        result = subprocess.run([str(REPO / 'target/debug/tinkery'), 'seed', 'wait', str(folder)],
                                capture_output=True, text=True, timeout=30, env=ENV)
        assert result.returncode == 1 and not result.stdout and 'Tinkery refused' in result.stderr, result
        result = subprocess.run([str(REPO / 'target/debug/tinkery'), '--wait-seconds', 'soon', 'seed', 'wait',
                                 str(folder)], capture_output=True, text=True, timeout=30, env=ENV)
        assert result.returncode != 0 and '--wait-seconds needs a number' in result.stderr, result
    print('PASS seed wait refuses a folder that is not a session, and a malformed time limit')


if __name__ == '__main__':
    stopped_worker_verification()
    refusals()
    shape_events()
    worker_events()
