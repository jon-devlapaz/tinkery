"""A headless agent confirm reaches the bundled tink-sdlc's stage 1 intake (#1055).

Tinkery's confirmation records and tink-sdlc's intake check them in two repositories; this journey
joins them. `seed new`, stub Shape steps and `seed step confirm` run as `--operator agent`, then the
bundled scaffold, copied into a TEST Git project, imports the seed. No model calls, TEST roots only.
"""
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

import test_launch as subprocess
from seed_command import Run
from shape_answer_terminal import BINARY, SEED

REPO = Path(__file__).resolve().parents[1]
# The installed scaffold, exactly as Tinkery bundles it.
SCAFFOLD = ('_system', '_shared', 'stages', '.tink/skillsets')


def git(project, *args):
    subprocess.run(['git', '-C', str(project), *args], check=True, capture_output=True,
                   env=subprocess.environment())


def main():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-intake-') as directory:
        run = Run(directory, [SEED], agent=True)
        session = Path(run.ok('new', 'goal.txt', drafting=False).strip())
        run.ok('step', str(session), 'look')
        run.ok('step', str(session), 'answer', 'TEST sample: one fixture line')
        draft = json.loads(run.ok('step', str(session), 'answer', 'skip'))['now']
        assert draft['stage'] == 'draft', draft
        run.ok('step', str(session), 'confirm', draft['sha256'], drafting=False)
        confirmation = json.loads((session / 'seed-confirmation.json').read_text())
        assert confirmation['operator'] == 'agent' and confirmation['actor']['declaration'] == 'declared: agent'

        project = Path(directory) / 'TEST-project'
        for part in SCAFFOLD:
            shutil.copytree(REPO / part, project / part)
        git(project, 'init', '-q')
        git(project, '-c', 'user.name=TEST', '-c', 'user.email=test@example.invalid', 'add', '-A')
        git(project, '-c', 'user.name=TEST', '-c', 'user.email=test@example.invalid', 'commit', '-qm', 'TEST scaffold')
        sdlc = [sys.executable, str(project / '_system/scripts/sdlc.py')]
        env = subprocess.environment()
        # An operator's tink compiles skills from a library this TEST HOME does not have; CI has no tink.
        stub = Path(directory) / 'TEST-bin'
        stub.mkdir()
        (stub / 'tink').write_text('#!/bin/sh\nexit 0\n')
        (stub / 'tink').chmod(0o755)
        env['PATH'] = f"{stub}{os.pathsep}{env['PATH']}"
        created = subprocess.run([*sdlc, 'new', 'test-intake'], cwd=project, env=env, capture_output=True, text=True)
        assert created.returncode == 0, created
        intake = subprocess.run([*sdlc, 'stage', 'test-intake', '1', '--seed-contract', str(session / 'seed-contract.md'),
                                 '--tinkery', str(BINARY)], cwd=project, env=env, capture_output=True, text=True)
        assert intake.returncode == 0, (intake.stdout, intake.stderr)
        assert 'agent-confirmed seed contract' in intake.stdout, intake.stdout
        metadata = json.loads((project / 'runs/test-intake/run.json').read_text())
        assert metadata['seed_contract']['confirmation'] == confirmation, metadata['seed_contract']
        print('seed intake handoff passed: a headless agent confirm imports into the bundled tink-sdlc, 1 stub call')


if __name__ == '__main__':
    main()
