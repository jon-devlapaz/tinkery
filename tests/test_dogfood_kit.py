"""`scripts/dogfood-kit.py` (#1060): one TEST root where `seed new` and `seed start` run against a
stub SDLC, with real paths only, and refusals for operator storage. No provider, no model calls."""
import json
import os
from pathlib import Path
import shlex
import sys
import tempfile

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
KIT = REPO / 'scripts/dogfood-kit.py'
ENV = subprocess.environment()
if not os.environ.get('TINKERY_TEST_SEED_FIXTURE'):
    if not (REPO / 'target/debug/tinkery').is_file() or not (REPO / 'target/debug/examples/seed_fixture').is_file():
        subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery',
                        '--example', 'seed_fixture'], cwd=REPO, env=ENV, check=True)
    os.environ['TINKERY_TEST_SEED_FIXTURE'] = str(REPO / 'target/debug/examples/seed_fixture')

from worker_terminal import Fixture
from worker_relay_authorization_terminal import authorization
from worker_terminal import CAP, MODEL


def kit(operator_home, *args, ok=True):
    env = subprocess.environment(ENV, home=operator_home)
    result = subprocess.run([str(KIT), *args], env=env, capture_output=True, text=True, timeout=60)
    assert (result.returncode == 0) == ok, result
    return json.loads(result.stdout) if ok else result.stderr


def exported(made):
    """The variables env.sh exports, as a sourcing shell would see them."""
    env = {}
    for line in Path(made['env']).read_text().splitlines():
        name, value = line.removeprefix('export ').split('=', 1)
        env[name] = shlex.split(value)[0]
    return env


def a_root_runs_seed_new_and_seed_start():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-kit-') as directory:
        base = Path(directory).resolve()
        operator = base / 'TEST-operator-home'
        (operator / '.tink/library').mkdir(parents=True)
        (operator / '.tink/library/skill.md').write_text('TEST skill\n')
        (operator / 'TEST-outside.md').write_text('TEST outside\n')
        (operator / '.tink/library/linked.md').symlink_to(operator / 'TEST-outside.md')
        (operator / '.pi/agent').mkdir(parents=True)
        (operator / '.pi/agent/auth.json').write_text('{"TEST": "secret"}\n')
        parent = base / 'TEST-parent'
        parent.mkdir()
        (operator / '.local/share/tink-sdlc/pi-durable/TEST-digest').mkdir(parents=True)
        made = kit(operator, 'new', '--parent', str(parent))
        assert made['copied'] == ['.tink', '.local/share/tink-sdlc/pi-durable'], made
        root = Path(made['root'])
        assert (root / 'home/.local/share/tink-sdlc/pi-durable/TEST-digest').is_dir(), made
        assert root.parent == parent and 'TEST' in root.name, made
        for key in ('root', 'env', 'home', 'tmp', 'sessions', 'records', 'links'):
            assert Path(made[key]).resolve() == Path(made[key]), f'{key} is not a real path'
        assert (root / 'home/.tink/library/skill.md').read_text() == 'TEST skill\n'
        assert not (root / 'home/.tink').is_symlink(), 'the tink library was linked, not copied'
        assert not (root / 'home/.tink/library/linked.md').exists(), 'a link in the tink library was copied'
        assert not list(root.rglob('auth.json')), 'the kit copied a Pi login'
        env = exported(made)
        assert env['HOME'] == made['home'] and env['TMPDIR'] == made['tmp'], env
        # A launcher installed in the root wins over the operator's own; Pi stays on PATH after it.
        assert env['PATH'].split(':')[:2] == [made['home'] + '/.local/bin', str(operator / '.local/bin')], env['PATH']
        # The operator's Rust toolchain, never a fresh download into the TEST HOME.
        assert env['CARGO_HOME'] == ENV['CARGO_HOME'] and env['RUSTUP_HOME'] == ENV['RUSTUP_HOME'], env
        # The full check runs inside the root: its launch guard test must not depend on TMPDIR's name.
        guard = subprocess.run([sys.executable, str(REPO / 'tests/test_launch_guard.py')],
                               env=subprocess.environment({**ENV, **env}, home=Path(made['home'])),
                               capture_output=True, text=True, timeout=120)
        assert guard.returncode == 0, guard.stderr
        # The operator's choice: workers use the operator's Pi sign-in in place, never a copy.
        assert env['PI_CODING_AGENT_DIR'] == str(operator / '.pi/agent') == made['pi_agent_dir'], env
        identity = subprocess.run(['git', 'config', 'user.email'], env=subprocess.environment(
            {**ENV, **env}, home=Path(made['home'])), capture_output=True, text=True)
        assert identity.stdout.strip() == 'dogfood-driver@example.invalid', identity

        # seed new saves a goal in the kit's session root.
        goal = root / 'tmp/goal.txt'
        goal.write_text('TEST: try the dogfood kit.\nDone when: seed start runs.\n')
        run_env = subprocess.environment({**ENV, **env}, home=Path(made['home']))
        session = subprocess.run([str(REPO / 'target/debug/tinkery'), '--operator', 'agent',
                                  *made['tinkery_options'], 'seed', 'new', str(goal), 'TEST kit'],
                                 env=run_env, capture_output=True, text=True, timeout=60)
        assert session.returncode == 0 and Path(session.stdout.strip()).parent == Path(made['sessions']), session

        # seed start runs a confirmed Tink in the same root, against the stub SDLC.
        fixture = Fixture(root / 'TEST-stub')
        path = authorization(fixture, 'matching')
        stub_env = {**fixture.env, **env, 'PATH': f"{fixture.root / 'bin'}:{env['PATH']}"}
        started = subprocess.run(
            [str(REPO / 'target/debug/tinkery'), '--operator', 'agent', '--sdlc-root', str(fixture.project),
             '--seed-session-root', str(fixture.sessions), '--record-root', made['records'],
             '--link-root', made['links'], '--worker-authorization', str(path),
             '--worker-model', MODEL, '--worker-responses', str(CAP), 'seed', 'start', str(fixture.session)],
            cwd=fixture.project, env=subprocess.environment(stub_env, home=Path(made['home'])),
            capture_output=True, text=True, timeout=120)
        assert started.returncode == 0 and json.loads(started.stdout)['run'] == 'test-worker', started
        assert len(fixture.admissions()) == 1 and not (fixture.root / 'unexpected-provider').exists()
        assert not (operator / '.local/bin').exists(), 'the kit wrote into the operator HOME'

        mirror = root / 'tmp/TEST-session.jsonl'
        mirror.write_text('\n'.join(json.dumps(row) for row in [
            {'type': 'session'}, {'type': 'message', 'message': {'role': 'user'}},
            {'type': 'message', 'message': {'role': 'assistant'}},
            {'type': 'message', 'message': {'role': 'toolResult'}},
            {'type': 'message', 'message': {'role': 'assistant'}}]) + '\n{"torn')
        assert kit(operator, 'count', str(mirror)) == {str(mirror): 2}
    print('PASS the kit root runs seed new and seed start, with real paths and copied, not linked, files')


def refusals():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-kit-refused-') as directory:
        base = Path(directory).resolve()
        operator = base / 'TEST-operator-home'
        for guarded in ('.local/share/tinkery', '.local/share/seed-me'):
            (operator / guarded).mkdir(parents=True)
            assert 'operator storage' in kit(operator, 'new', '--parent', str(operator / guarded), ok=False)
        assert 'operator storage' in kit(operator, 'new', '--parent', str(operator), ok=False)
        repo = base / 'TEST-repo'
        repo.mkdir()
        subprocess.run(['git', 'init', '-q', str(repo)], env=ENV, check=True)
        assert 'Git repository' in kit(operator, 'new', '--parent', str(repo), ok=False)
        # Nothing else in HOME can be copied in, so no login reaches a TEST root.
        assert 'unrecognized arguments' in kit(operator, 'new', '--parent', str(base), '--copy-home', '.pi', ok=False)
        assert not [p for p in base.iterdir() if p.name.startswith('tinkery-TEST-dogfood-')], 'a refusal created a root'
        # A parent reached through a link gives a root on its real path.
        (base / 'TEST-link').symlink_to(base / 'TEST-repo/..')
        made = kit(operator, 'new', '--parent', str(base / 'TEST-link'))
        assert Path(made['root']).parent == base and Path(made['root']).resolve() == Path(made['root']), made
    print('PASS the kit refuses operator storage, a repository and any --copy-home')


if __name__ == '__main__':
    refusals()
    a_root_runs_seed_new_and_seed_start()
