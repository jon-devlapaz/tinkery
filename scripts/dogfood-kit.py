#!/usr/bin/env python3
"""Set up one isolated TEST root for an agent-driven dogfood run, or count a run's responses.

`dogfood-kit.py new [--parent DIR] [--copy-home RELATIVE]...` creates a fresh TEST root under a
real temporary folder and prints it as JSON. Inside it: a HOME with a Git identity, a real
TMPDIR, and Tinkery's session, record and link roots. `--copy-home` copies a path from your
HOME into the TEST HOME, never linking it: for example `.tink` for the tink library, or
`.local/share/tink-sdlc/pi-durable` for the Pi Durable install. `env.sh` in the root exports
HOME, TMPDIR and PATH with your `~/.local/bin` first, and points Playwright at your existing
browser cache when there is one. Source it, then pass `tinkery_options` before `seed`.

`dogfood-kit.py count SESSION.jsonl...` prints the assistant responses each Pi session file
records, which is what a worker response cap counts.

Refuses: a root inside default operator storage, inside your HOME's data folders or inside a
Git repository; a `--copy-home` path that is missing, absolute or leaves your HOME.
Never writes outside the new root, starts nothing and makes no model calls. It copies only what
`--copy-home` names, so logins stay your step: see docs/terminal-setup.md#dogfood-kit.
"""
import argparse
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile

# Operator data the kit must never hold a root in, relative to HOME.
GUARDED = ('.local/share/tinkery', '.local/share/seed-me', '.local/share/tink-sdlc', '.pi')
PLAYWRIGHT = ('Library/Caches/ms-playwright', '.cache/ms-playwright')


def refuse(message):
    sys.exit(f'dogfood-kit: {message} Nothing was created.')


def new(args):
    home = Path(os.environ['HOME']).resolve()
    parent = Path(args.parent or tempfile.gettempdir()).resolve()
    if parent == home or any(parent.is_relative_to(home / guarded) for guarded in GUARDED):
        refuse(f'{parent} is operator storage.')
    inside = subprocess.run(['git', '-C', str(parent), 'rev-parse', '--show-toplevel'],
                            capture_output=True, text=True)
    if inside.returncode == 0:
        refuse(f'{parent} is inside the Git repository {inside.stdout.strip()}; sessions must live outside one.')
    copies = []
    for relative in args.copy_home:
        source = (home / relative).resolve()
        if Path(relative).is_absolute() or not source.is_relative_to(home) or not source.exists():
            refuse(f'--copy-home {relative} is not an existing path inside your HOME.')
        copies.append((relative, source))

    root = Path(tempfile.mkdtemp(prefix='tinkery-TEST-dogfood-', dir=parent))
    test_home = root / 'home'
    paths = {name: root / name for name in ('home', 'tmp', 'sessions', 'records', 'links')}
    for path in paths.values():
        path.mkdir()
    (test_home / '.local/bin').mkdir(parents=True)
    (test_home / '.gitconfig').write_text(
        '[user]\n\tname = TEST dogfood driver\n\temail = dogfood-driver@example.invalid\n')
    for relative, source in copies:
        target = test_home / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        if source.is_dir():
            shutil.copytree(source, target, symlinks=True)
        else:
            shutil.copy2(source, target)
    env = {
        'HOME': str(test_home),
        'TMPDIR': str(paths['tmp']),
        'PATH': os.pathsep.join([str(home / '.local/bin'), str(test_home / '.local/bin'),
                                 os.environ.get('PATH', '')]),
        'GIT_CONFIG_NOSYSTEM': '1',
    }
    cache = next((home / c for c in PLAYWRIGHT if (home / c).is_dir()), None)
    if cache:
        env['PLAYWRIGHT_BROWSERS_PATH'] = str(cache.resolve())
    (root / 'env.sh').write_text(''.join(f'export {k}={shlex.quote(v)}\n' for k, v in env.items()))
    for path in [root, *paths.values()]:
        if path.resolve() != path:
            refuse(f'{path} is not a real path.')
    print(json.dumps({
        'root': str(root),
        'env': str(root / 'env.sh'),
        **{name: str(path) for name, path in paths.items()},
        'copied': [relative for relative, _ in copies],
        'playwright_cache': env.get('PLAYWRIGHT_BROWSERS_PATH'),
        'tinkery_options': ['--seed-session-root', str(paths['sessions']),
                            '--record-root', str(paths['records']), '--link-root', str(paths['links'])],
    }, indent=2))


def count(args):
    totals = {}
    for name in args.sessions:
        responses = 0
        for line in Path(name).read_text().splitlines():
            try:
                row = json.loads(line)
            except json.JSONDecodeError:
                continue  # a torn last line from a crash
            if row.get('type') == 'message' and row.get('message', {}).get('role') == 'assistant':
                responses += 1
        totals[name] = responses
    print(json.dumps(totals, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    made = commands.add_parser('new', help='create one TEST root')
    made.add_argument('--parent', help='a real temporary folder (default: the system temporary folder)')
    made.add_argument('--copy-home', action='append', default=[], metavar='RELATIVE',
                      help='copy this path from your HOME into the TEST HOME')
    counted = commands.add_parser('count', help='count assistant responses in Pi session files')
    counted.add_argument('sessions', nargs='+')
    args = parser.parse_args()
    {'new': new, 'count': count}[args.command](args)


if __name__ == '__main__':
    main()
