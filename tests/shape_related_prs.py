"""A goal that names an issue shows the open and merged PRs that reference it, as a Shape finding
with the first probe (#1054). A stub gh and a stub Pi; no model call, no GitHub write, no block."""
import json
import os
from pathlib import Path
import sys
import tempfile

from seed_command import Run

TIMELINE = [
    {'event': 'labeled'},
    {'event': 'cross-referenced', 'source': {'issue': {'number': 252, 'title': 'TEST fix the card', 'state': 'closed',
     'html_url': 'https://github.com/TEST/app/pull/252', 'pull_request': {'merged_at': '2026-11-27T00:00:00Z'}}}},
    {'event': 'cross-referenced', 'source': {'issue': {'number': 253, 'title': 'TEST open duplicate', 'state': 'open',
     'html_url': 'https://github.com/TEST/app/pull/253', 'pull_request': {'merged_at': None}}}},
    {'event': 'cross-referenced', 'source': {'issue': {'number': 254, 'title': 'TEST closed unmerged', 'state': 'closed',
     'html_url': 'https://github.com/TEST/app/pull/254', 'pull_request': {'merged_at': None}}}},
    {'event': 'cross-referenced', 'source': {'issue': {'number': 9, 'title': 'TEST an issue, not a PR',
     'state': 'open', 'html_url': 'https://github.com/TEST/app/issues/9'}}},
]


def stub_gh(folder, answer):
    bin = folder / 'TEST-bin'
    bin.mkdir()
    gh = bin / 'gh'
    gh.write_text(f'#!{sys.executable}\nimport json, sys\n'
                  f'open({str(folder / "gh-calls.jsonl")!r}, "a").write(json.dumps(sys.argv[1:]) + "\\n")\n'
                  f'{answer}\n')
    gh.chmod(0o755)
    os.environ['PATH'] = f'{bin}:{os.environ["PATH"]}'
    return folder / 'gh-calls.jsonl'


def first_look(goal, answer):
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-related-prs-') as directory:
        path = os.environ['PATH']
        try:
            run = Run(directory, [])
            calls = stub_gh(run.cwd, answer)
            (run.cwd / 'goal.txt').write_text(goal)
            session = run.ok('new', 'goal.txt', 'TEST issue 1054', drafting=False).strip()
            asked = json.loads(run.ok('step', session, 'look'))['now']
            ledger = json.loads((Path(session) / 'ledger.json').read_text())
            assert run.calls() == [], 'the first look reached the stub model'
            gh = [json.loads(line) for line in calls.read_text().splitlines()] if calls.exists() else []
            return asked, ledger, gh
        finally:
            os.environ['PATH'] = path


def a_named_issue_shows_its_open_and_merged_prs():
    asked, ledger, gh = first_look('TEST: fix the card in #241.\nDone when: it shows.\n',
                                   f'print(json.dumps({TIMELINE!r}))')
    assert gh == [['api', 'repos/{owner}/{repo}/issues/241/timeline?per_page=100']], gh
    [fact] = [n for n in ledger['nodes'] if n['id'] == 'related-prs']
    assert fact['answer'] == ('#241: merged PR #252 "TEST fix the card" https://github.com/TEST/app/pull/252; '
                              'open PR #253 "TEST open duplicate" https://github.com/TEST/app/pull/253.'), fact
    assert fact['kind'] == 'fact' and fact['authority'] == 'evidence', fact
    # It is a finding beside the first probe, not a block: the real-sample question still comes.
    assert asked['stage'] == 'question' and asked['id'] == 'probe-real-sample', asked
    assert '#252' in json.dumps(asked['found']), asked['found']
    print('PASS a goal naming an issue shows its open and merged PRs as a Shape finding')


def a_failed_read_is_unknown_and_no_issue_means_no_read():
    asked, ledger, gh = first_look('TEST: fix https://github.com/TEST/app/issues/7 now.\n', 'sys.exit(1)')
    assert gh == [['api', 'repos/TEST/app/issues/7/timeline?per_page=100']], gh
    [fact] = [n for n in ledger['nodes'] if n['id'] == 'related-prs']
    assert fact['answer'] == 'TEST/app#7: gh could not read its pull requests, so they are unknown.', fact
    assert asked['id'] == 'probe-real-sample', asked
    asked, ledger, gh = first_look('TEST: tidy the README.\n', 'raise SystemExit(98)')
    assert gh == [] and not [n for n in ledger['nodes'] if n['id'] == 'related-prs'], (gh, ledger['nodes'])
    print('PASS a failed gh read is recorded as unknown, and a goal naming no issue reads nothing')


if __name__ == '__main__':
    a_named_issue_shows_its_open_and_merged_prs()
    a_failed_read_is_unknown_and_no_issue_means_no_read()
