#!/usr/bin/env python3
"""Replay recorded Shape replies through today's gates, and count what they refuse. Zero-call.

Usage: python3 -I scripts/shape-eval.py --binary PATH --output NEW_DIR ROUND_ROOT...

A ROUND_ROOT is a dogfood TEST root: sessions/session-*/ holds ledger.json and the kept Pi
transcripts, and home/dev/ holds the one checkout Shape read. For each session the script
starts a fresh session from the same goal with `tinkery seed new`, then takes `seed step`
actions through a stub Pi that prints the recorded replies in order. A question is answered with
the words the session recorded for the same question id. Each reply is accepted or refused by
the binary under test, so a gate change shows up as a changed count.

Promises: makes no model or provider call; reads only the given roots; writes only inside
NEW_DIR and a temporary TEST HOME; never changes a recorded session or checkout.
Refuses: an existing NEW_DIR, and a root with no session.
Limits: a replay stops when Shape asks a question the session never answered, or reaches a draft
with replies left (an objection, revision or retry the replay does not reproduce). Both are
reported as diverged, not counted as refusals. Think answers are not replayed.
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

# The stub Pi: logs each Shape call and prints the next recorded reply.
HOST = r'''#!/usr/bin/env python3
import json, os, pathlib, sys
r = json.load(sys.stdin)
home = pathlib.Path(os.environ['SHAPE_EVAL_DIR'])
with (home / 'calls.jsonl').open('a') as f:
    f.write(json.dumps({'kind': r.get('kind', 'shape')}) + '\n')
queue = json.loads((home / 'replies.json').read_text())
if not queue:
    sys.exit(3)
(home / 'replies.json').write_text(json.dumps(queue[1:]))
print(queue[0])
'''


def refuse(message):
    sys.exit(f'shape-eval: {message}')


def reply_text(transcript):
    """The last assistant text in one Pi session file: the reply Tinkery decoded."""
    text = None
    for line in transcript.read_text().splitlines():
        message = json.loads(line).get('message') or {}
        if message.get('role') == 'assistant' and isinstance(message.get('content'), list):
            parts = [c.get('text', '') for c in message['content'] if c.get('type') == 'text']
            if any(parts):
                text = ''.join(parts)
    return text


def kind(reason):
    """A refusal's rule, with its specific words, numbers and quotes removed, for grouping."""
    if reason.startswith('Error: "'):
        reason = json.loads(reason[len('Error: '):])
    for prefix in ('Your answer is saved. ', 'Tinkery refused: ', 'The model step failed: ',
                   'No Tink was drafted: '):
        reason = reason.removeprefix(prefix)
    reason = re.sub(r'`[^`]*`|"[^"]*"|\([^)]*\)', '…', reason)
    reason = re.sub(r'\b[\w-]*\d[\w-]*\b', 'N', reason)
    return reason.split('. ')[0].split('; ')[0][:120]


def replay(binary, session, folder, work):
    ledger = json.loads((session / 'ledger.json').read_text())
    goal = next(n['answer'] for n in ledger['nodes'] if n['id'] == 'goal')
    answers = {n['id']: n['answer'] for n in ledger['nodes']
               if n.get('kind') == 'decision' and isinstance(n.get('answer'), str) and n['id'] != 'goal'}
    transcripts = sorted((session / 'transcripts').glob('pi-*/*.jsonl'), key=lambda p: p.parent.name)
    replies = [t for t in map(reply_text, transcripts) if t is not None]
    work.mkdir()
    host = work / 'pi'
    host.write_text(HOST)
    host.chmod(0o755)
    (work / 'replies.json').write_text(json.dumps(replies))
    (work / 'goal.txt').write_text(goal)
    calls = work / 'calls.jsonl'
    options = ['--operator', 'agent', '--seed-session-root', str(work / 'sessions'),
               '--record-root', str(work / 'records')]
    drafting = ['--shape-pi', '--model', 'test/model', '--pi-command', str(host),
                '--shape-budget', str(len(replies) + 1)]
    env = {**os.environ, 'SHAPE_EVAL_DIR': str(work), 'HOME': str(work.parent / 'home'),
           'TINKERY_NODE': '/tinkery-TEST-no-node'}
    for name in ('PI_CODING_AGENT_DIR', 'PI_CODING_AGENT_SESSION_DIR'):
        env.pop(name, None)

    def seed(*args, model=True):
        return subprocess.run([str(binary), *options, *(drafting if model else []), 'seed', *args],
                              cwd=folder, env=env, stdin=subprocess.DEVNULL, capture_output=True,
                              text=True, timeout=120)

    made = seed('new', str(work / 'goal.txt'), 'shape-eval replay', model=False)
    if made.returncode:
        return {'session': str(session), 'error': made.stderr.strip()}
    replayed = made.stdout.strip()
    outcomes, stop = [], None
    for _ in range(4 * len(replies) + 8):
        used = len(calls.read_text().splitlines()) if calls.exists() else 0
        if used >= len(replies):
            stop = 'all replies used'
            break
        now = json.loads(seed('show', replayed, model=False).stdout)['now']
        if now['stage'] in ('draft', 'ready'):
            stop = f"diverged: {now['stage']} with {len(replies) - used} replies left"
            break
        if now['stage'] in ('question', 'review'):
            if now['id'] not in answers:
                stop = f"diverged: no recorded answer for {now['id']}"
                break
            action = ['answer', answers[now['id']]]
        else:
            action = ['look']
        result = seed('step', replayed, *action)
        after = len(calls.read_text().splitlines()) if calls.exists() else 0
        for _ in range(after - used):
            refused = result.returncode != 0
            outcomes.append({'accepted': not refused, **({'reason': result.stderr.strip()} if refused else {})})
    return {'session': str(session), 'replies': len(replies), 'outcomes': outcomes,
            'stop': stop or 'step limit'}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('--binary', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('roots', nargs='+', type=Path)
    args = parser.parse_args()
    if args.output.exists():
        refuse(f'{args.output} exists; name a new directory')
    cases = []
    for root in args.roots:
        sessions = sorted(root.glob('sessions/session-*/ledger.json'))
        checkouts = [p for p in (root / 'home/dev').iterdir() if p.is_dir()] if (root / 'home/dev').is_dir() else []
        if not sessions or len(checkouts) != 1:
            refuse(f'{root} needs sessions/session-*/ledger.json and one checkout in home/dev')
        cases += [(s.parent, checkouts[0]) for s in sessions]
    args.output.mkdir(parents=True)
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-shape-eval-') as scratch:
        (Path(scratch) / 'home').mkdir()
        results = [replay(args.binary.resolve(), session, folder, Path(scratch) / f'case-{i}')
                   for i, (session, folder) in enumerate(cases)]
    outcomes = [o for r in results for o in r.get('outcomes', [])]
    refusals = {}
    for o in outcomes:
        if not o['accepted']:
            refusals[kind(o['reason'])] = refusals.get(kind(o['reason']), 0) + 1
    summary = {
        'sessions': len(results),
        'replies_replayed': len(outcomes),
        'accepted': sum(o['accepted'] for o in outcomes),
        'refused': len(outcomes) - sum(o['accepted'] for o in outcomes),
        'diverged': sum(1 for r in results if str(r.get('stop', '')).startswith('diverged')),
        'errors': sum(1 for r in results if 'error' in r),
        'refusals_by_rule': dict(sorted(refusals.items(), key=lambda kv: -kv[1])),
    }
    (args.output / 'report.json').write_text(json.dumps({'summary': summary, 'cases': results}, indent=2))
    print(json.dumps(summary, indent=2))


if __name__ == '__main__':
    main()
