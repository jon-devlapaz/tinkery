"""`seed start` is F2 without the screen: the same authorization record and the same refusals,
with stub SDLC admissions and no provider."""
import json
import os
from pathlib import Path
import tempfile

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
ENV = subprocess.environment()
if not os.environ.get('TINKERY_TEST_SEED_FIXTURE'):
    if not (REPO / 'target/debug/tinkery').is_file() or not (REPO / 'target/debug/examples/seed_fixture').is_file():
        subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery',
                        '--example', 'seed_fixture'], cwd=REPO, env=ENV, check=True)
    os.environ['TINKERY_TEST_SEED_FIXTURE'] = str(REPO / 'target/debug/examples/seed_fixture')

from worker_terminal import CAP, END, F2, MODEL, Fixture, Terminal, open_review
from worker_relay_authorization_terminal import authorization

ALLOWED = ('matching', 'standing')
REFUSED = ('absent', 'seed', 'model', 'cap', 'malformed', 'standing-gray')


def command(fixture, path, operator='agent', budget=True, driver=None, verify=False):
    args = [str(REPO / 'target/debug/tinkery'), '--operator', operator,
            '--sdlc-root', str(fixture.project), '--seed-session-root', str(fixture.sessions),
            '--record-root', str(fixture.root / 'TEST-records'),
            '--link-root', str(fixture.root / 'TEST-links')]
    if path is not None:
        args.extend(['--worker-authorization', str(path)])
    if budget:
        args.extend(['--worker-model', MODEL, '--worker-responses', str(CAP)])
    if driver is not None:
        args.extend(['--driver-session', driver])
    if verify:
        args.append('--verify-worker-commit')
    args.extend(['seed', 'start', str(fixture.session)])
    return subprocess.run(args, cwd=fixture.project, env=fixture.env, capture_output=True,
                          text=True, timeout=120)


def record(fixture):
    """The start's authorization record with this fixture's own folder named generically."""
    build = Path(fixture.read()['run']['checkout'])
    path = build / 'runs/test-worker/worker-authorization.jsonl'
    if not path.exists():
        return None
    return path.read_text().replace(str(fixture.root), 'TEST-ROOT')


def by_screen(case):
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-screen-') as directory:
        fixture = Fixture(Path(directory).resolve(), gray=case == 'standing-gray')
        path = authorization(fixture, case)
        terminal = Terminal(fixture, 100, 30, operator='agent', authorization=path, mono=True)
        try:
            open_review(terminal)
            terminal.send(END, 'esc back')
            os.write(terminal.master, F2)
            terminal.wait(lambda: 'Request refused or uncertain:' in terminal.flat()
                          or 'Worker: turn ended;' in terminal.flat())
            return terminal.flat(), len(fixture.admissions()), record(fixture) if fixture.admissions() else None
        finally:
            terminal.close()


def by_command(case):
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-command-') as directory:
        fixture = Fixture(Path(directory).resolve(), gray=case == 'standing-gray')
        path = authorization(fixture, case)
        originals = {name: (fixture.session / name).read_bytes()
                     for name in ('seed-contract.md', 'ledger.json', 'seed-confirmation.json')}
        result = command(fixture, path)
        for name, original in originals.items():
            assert (fixture.session / name).read_bytes() == original, 'start changed goal/seed consent'
        assert not (fixture.root / 'unexpected-provider').exists()
        if case in REFUSED:
            assert result.returncode != 0, result
            assert not fixture.mutations(), f'unauthorized admission: seed start created work\n{result}'
            assert not fixture.admissions()
            return result, 0, None
        assert result.returncode == 0, result
        started = json.loads(result.stdout)
        assert started['run'] == 'test-worker' and started['step'] == 'build', started
        assert started['model'] == MODEL and started['response_cap'] == CAP, started
        assert 'Tink Contract SHA-256:' in result.stderr, 'the F2 disclosure was not shown'
        return result, len(fixture.admissions()), record(fixture)


def same_as_screen(case):
    shown, screen_admissions, screen_record = by_screen(case)
    result, admissions, start_record = by_command(case)
    assert admissions == screen_admissions, (case, admissions, screen_admissions)
    if case in REFUSED:
        # The refusal before its retry words; the screen says F2, the command names itself.
        reason = ' '.join(result.stderr.split()).split('Error: ', 1)[1].strip('"')
        reason = reason.split(' Nothing was started')[0]
        assert reason and reason in shown, f'{case}: command refused with {reason!r}; screen showed:\n{shown}'
    else:
        assert start_record == screen_record, f'{case}:\n{start_record}\n!=\n{screen_record}'
    print(f'PASS seed start {case} matches F2')


def needs_allowance_and_checkout():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-command-') as directory:
        fixture = Fixture(Path(directory).resolve())
        path = authorization(fixture, 'matching')
        result = command(fixture, path, budget=False)
        assert result.returncode != 0 and 'No worker allowance' in result.stderr, result
        assert not fixture.mutations()
        undeclared = subprocess.run(
            [str(REPO / 'target/debug/tinkery'), '--sdlc-root', str(fixture.project),
             'seed', 'start', str(fixture.session)],
            cwd=fixture.project, env=fixture.env, capture_output=True, text=True, timeout=60)
        assert undeclared.returncode != 0 and '--operator human|agent' in undeclared.stderr, undeclared
        rootless = subprocess.run(
            [str(REPO / 'target/debug/tinkery'), '--operator', 'agent',
             '--seed-session-root', str(fixture.sessions), 'seed', 'start', str(fixture.session)],
            cwd=fixture.project, env=fixture.env, capture_output=True, text=True, timeout=60)
        assert rootless.returncode != 0 and 'needs --sdlc-root' in rootless.stderr, rootless
        # --snapshot promises no model requests, so it never starts a worker.
        snapshot = subprocess.run(
            [str(REPO / 'target/debug/tinkery'), '--operator', 'agent', '--snapshot',
             '--sdlc-root', str(fixture.project), '--seed-session-root', str(fixture.sessions),
             '--worker-authorization', str(path), '--worker-model', MODEL,
             '--worker-responses', str(CAP), 'seed', 'start', str(fixture.session)],
            cwd=fixture.project, env=fixture.env, capture_output=True, text=True, timeout=60)
        assert snapshot.returncode != 0 and 'drop --snapshot' in snapshot.stderr, snapshot
        assert not fixture.mutations() and not fixture.admissions(), 'a --snapshot start created work'
        # A second start of the same Tink is refused, as Approve refuses it.
        first = command(fixture, path)
        assert first.returncode == 0, first
        again = command(fixture, path)
        assert again.returncode != 0 and 'already started' in again.stderr, again
        assert len(fixture.admissions()) == 1, 'one Tink admitted two workers'
    print('PASS seed start needs an allowance, a declaration and a checkout, and starts once')


def resumes_a_run_that_never_launched():
    """A start refused after its run exists continues that run; a launched worker is Watch's."""
    for scenario, refusal in [('stage3-refused', 'stage 3 not opened'),
                              ('launch-refused', 'prepared step retained')]:
        with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-resume-') as directory:
            fixture = Fixture(Path(directory).resolve(), scenario=scenario)
            path = authorization(fixture, 'matching')
            first = command(fixture, path)
            assert first.returncode != 0 and refusal in first.stderr, first
            # The refused launch is logged as an attempt; SDLC kept its step prepared.
            tried = len(fixture.admissions())
            assert fixture.read()['run'] and fixture.read().get('step', {}).get('state', 'prepared') == 'prepared'
            # Without the operator's words the agent continues nothing.
            refused = command(fixture, None)
            assert refused.returncode != 0 and len(fixture.admissions()) == tried, refused
            # Only Approve's "already started" refusal continues a run; any other refusal stands.
            ledger = fixture.session / 'ledger.json'
            kept = ledger.read_bytes()
            ledger.write_text('TEST unreadable ledger')
            other = command(fixture, path)
            ledger.write_bytes(kept)
            assert other.returncode != 0 and 'Nothing was started' in other.stderr, other
            assert 'never launched' not in other.stderr and len(fixture.admissions()) == tried, other
            again = command(fixture, path)
            assert again.returncode == 0, again
            resumed = json.loads(again.stdout)
            assert resumed['run'] == 'test-worker' and resumed['step'] == 'build', resumed
            assert 'never launched' in again.stderr and 'Tink Contract SHA-256:' in again.stderr, again
            for line in ('(one response may already be in flight)', 'Commit project changes first.',
                         'The worker may edit, run commands and commit inside its build checkout.'):
                assert line in again.stderr, again.stderr
            assert len(fixture.admissions()) == tried + 1, fixture.admissions()
            assert len([c for c in fixture.calls() if c['argv'][0] == 'new']) == 1, 'a second run was created'
            third = command(fixture, path)
            assert third.returncode != 0 and 'already started' in third.stderr, third
            assert len(fixture.admissions()) == tried + 1, 'one Tink admitted two workers'
        print(f'PASS seed start continues a run whose worker never launched ({scenario})')
    # A prepared later step follows a worker that ran: Watch owns that run, so seed start refuses it.
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-resume-') as directory:
        fixture = Fixture(Path(directory).resolve(), scenario='launch-refused')
        path = authorization(fixture, 'matching')
        assert command(fixture, path).returncode != 0
        tried = len(fixture.admissions())
        state = json.loads(fixture.state.read_text())
        state['step']['name'] = 'build-2'
        fixture.state.write_text(json.dumps(state))
        later = command(fixture, path)
        assert later.returncode != 0 and 'already started' in later.stderr, later
        assert len(fixture.admissions()) == tried, 'seed start launched a later step'
    print('PASS seed start refuses a prepared later step')


def a_human_types_the_start():
    """A human's typed `seed start` is their own start: no relayed words and no screen."""
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-human-') as directory:
        fixture = Fixture(Path(directory).resolve())
        result = command(fixture, None, operator='human')
        assert result.returncode == 0, result
        started = json.loads(result.stdout)
        assert started['run'] == 'test-worker' and started['model'] == MODEL, started
        assert 'Tink Contract SHA-256:' in result.stderr, 'the F2 disclosure was not shown'
        assert len(fixture.admissions()) == 1, fixture.admissions()
    # The same command from an agent without relayed words starts nothing.
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-human-') as directory:
        fixture = Fixture(Path(directory).resolve())
        agent = command(fixture, None)
        assert agent.returncode != 0 and not fixture.mutations() and not fixture.admissions(), agent
    print('PASS seed start by a human needs only the typed command; an agent needs relayed words')


def the_driver_session_is_a_recorded_link():
    """An agent names its own session; the admission records the ID, and the trace shows it."""
    driver = 'TEST-codex-session-0001'
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-driver-') as directory:
        fixture = Fixture(Path(directory).resolve())
        path = authorization(fixture, 'matching')
        for operator, bad, refusal in [('human', driver, 'requires --operator agent'),
                                       ('agent', 'TEST\nforged', 'printable session ID'),
                                       ('agent', ' ', 'printable session ID')]:
            refused = command(fixture, path, operator=operator, driver=bad)
            assert refused.returncode != 0 and refusal in refused.stderr, refused
        assert not fixture.mutations() and not fixture.admissions(), 'a refused driver session started work'
        started = command(fixture, path, driver=driver)
        assert started.returncode == 0, started
        admission = json.loads(record(fixture).splitlines()[0])
        assert admission['driver_session'] == driver, admission
    print('PASS seed start records the driver session ID only for an agent, and refuses a malformed ID')


def verify_only_with_a_grant():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-verify-') as directory:
        fixture = Fixture(Path(directory).resolve())
        path = authorization(fixture, 'matching')
        refused = command(fixture, path, verify=True)
        assert 'verification_words' in refused.stderr and not fixture.mutations(), refused
        words = 'TEST check the exact commit submitted by this worker.'
        path.write_text(json.dumps(dict(json.loads(path.read_text()), verification_words=words)))
        refused = command(fixture, path, verify=True)
        assert 'does not support Build and verify' in refused.stderr and not fixture.mutations(), refused
        fixture.change(lambda state: state.update(capabilities=['verify-worker-commit']))
        started = command(fixture, path, verify=True)
        assert started.returncode == 0 and json.loads(started.stdout)['verify_worker_commit'], started
        recorded = json.loads(record(fixture).splitlines()[0])
        assert recorded['verify_worker_commit'] and recorded['authorization']['verification_words'] == words
        assert len(fixture.admissions()) == 1 and fixture.read()['step']['verify_worker_commit']
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-start-verify-') as directory:
        fixture = Fixture(Path(directory).resolve())
        fixture.change(lambda state: state.update(capabilities=['verify-worker-commit'], drop_grant=True))
        refused = command(fixture, None, operator='human', verify=True)
        assert refused.returncode and not fixture.admissions(), refused
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-screen-verify-') as directory:
        fixture = Fixture(Path(directory).resolve())
        fixture.change(lambda state: state.update(capabilities=['verify-worker-commit']))
        terminal = Terminal(fixture, 100, 30, operator='human', mono=True)
        try:
            open_review(terminal)
            terminal.send(END, 'v Build and verify')
            assert not fixture.mutations()
            terminal.send(b'v', 'Worker: turn ended')
            assert fixture.read()['step']['verify_worker_commit'] and len(fixture.admissions()) == 1
        finally:
            terminal.close()
    print('PASS screen and command authorize only the disclosed worker commit checks')


if __name__ == '__main__':
    verify_only_with_a_grant()
    the_driver_session_is_a_recorded_link()
    needs_allowance_and_checkout()
    resumes_a_run_that_never_launched()
    a_human_types_the_start()
    for case in (*ALLOWED, *REFUSED):
        same_as_screen(case)
