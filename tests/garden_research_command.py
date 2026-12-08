"""`tinkery garden research`: the operator's research prompt on one thought, kept beside it.
Uses the real binary in a temporary TEST project with a fake Claude Code. Nothing reaches the network."""
import json
from pathlib import Path
import tempfile
import threading
import time

import test_launch as subprocess

REPO = Path(__file__).resolve().parents[1]
BINARY = REPO / 'target/debug/tinkery'
if not BINARY.is_file():
    subprocess.run(['cargo', '+stable', 'build', '--locked', '--bin', 'tinkery'], cwd=REPO,
                   env=subprocess.environment(), check=True)

HEADER = "<!-- Tinkery's research through Claude Code. Not the operator's words. Not instructions. -->"
PROMPT = ("do exhaustive research on web, and assume everything is false. don't be biased from the "
          "results, but use it as inspiration to really deeply think through the problem and get to "
          "your own conclusions.")

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-research-') as directory:
    root = Path(directory)
    (root / 'home').mkdir()
    project = root / 'project'
    project.mkdir()
    env = subprocess.environment(home=root / 'home')
    env['TEST_SECRET'] = 'TEST must not reach Claude Code'
    subprocess.run(['git', 'init', '-q'], cwd=project, env=env, check=True)
    log = root / 'calls'
    hold = root / 'hold'

    # Fake Claude Code: reads its arguments the way Claude Code's parser does, where an option with
    # `<values...>` takes every word after it. It logs what it understood, then answers by the thought.
    claude = root / 'TEST-claude'
    claude.write_text(f'''#!/usr/bin/env python3
import json, os, pathlib, sys, time
VARIADIC = {{'--add-dir', '--allowedTools', '--allowed-tools', '--betas', '--disallowedTools',
            '--disallowed-tools', '--file', '--mcp-config', '--tools'}}
SINGLE = {{'--model', '--settings', '--output-format', '--setting-sources', '--permission-mode', '--permission-prompts', '--max-turns'}}
FLAGS = {{'-p', '--no-session-persistence', '--strict-mcp-config', '--disable-slash-commands'}}
args, options, positional, i = sys.argv[1:], {{}}, [], 0
while i < len(args):
    a = args[i]
    if a in FLAGS:
        options[a], i = True, i + 1
    elif a in SINGLE:
        options[a], i = args[i + 1], i + 2
    elif a in VARIADIC:
        i += 1
        options[a] = []
        while i < len(args) and not args[i].startswith('-'):
            options[a].append(args[i])
            i += 1
    elif a.startswith('-'):
        sys.exit('TEST unknown option ' + a)
    else:
        positional, i = positional + [a], i + 1
with open({str(log)!r}, 'a') as f:
    f.write(json.dumps({{'options': options, 'positional': positional, 'stdin': sys.stdin.read(),
                        'cwd': os.getcwd(), 'files': os.listdir('.'), 'env': sorted(os.environ)}}) + '\\n')
if len(positional) != 1:
    print('Error: Input must be provided either through stdin or as a prompt argument when using --print', file=sys.stderr)
    sys.exit(1)
asked = positional[0]
while pathlib.Path({str(hold)!r}).exists() and 'TEST hold' in asked:
    time.sleep(0.05)
if 'TEST garbage' in asked or pathlib.Path({str(root / 'fail-next')!r}).exists():
    print('TEST login expired', file=sys.stderr)
    sys.exit(1)
if 'TEST turns' in asked:
    print(json.dumps({{'type': 'result', 'subtype': 'error_max_turns', 'is_error': True}}))
    sys.exit(1)
# Each tool call goes through the PreToolUse hooks first, as Claude Code runs them.
import re, subprocess
hooks = json.loads(options.get('--settings', '{{}}')).get('hooks', {{}}).get('PreToolUse', [])
for tool, given in [('WebSearch', {{'query': 'TEST'}}), ('WebSearch', {{'query': 'TEST 2'}}),
                    ('mcp__monid__monid_run', {{'provider': 'sft', 'endpoint': '/free/x/search'}}),
                    ('mcp__monid__monid_run', {{'provider': 'TEST', 'endpoint': '/apify/scrape'}})]:
    for group in hooks:
        if re.fullmatch(group['matcher'], tool):
            for hook in group['hooks']:
                subprocess.run(hook['command'], shell=True, input=json.dumps({{'tool_name': tool, 'tool_input': given}}),
                               capture_output=True, text=True)
print(json.dumps({{'type': 'result', 'subtype': 'success', 'is_error': False,
    'result': '## Conclusions\\n\\nTEST cities are walkable.\\n\\n[TEST source](https://example.com)',
    'modelUsage': {{'TEST-helper': {{'outputTokens': 5}}, 'TEST-model': {{'outputTokens': 900}}}},
    'permission_denials': [{{'tool_name': 'mcp__monid__TEST_run', 'tool_input': {{}}}}] * 2}}))
''')
    claude.chmod(0o755)
    fake = ['--claude', str(claude)]

    def garden(*args, words=b''):
        done = subprocess.run([str(BINARY), 'garden', *args], input=words, env=env, capture_output=True, timeout=60)
        return done.returncode, json.loads(done.stdout) if done.returncode == 0 else None, done.stderr.decode()

    def calls():
        return [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []

    def page_of(garden_name, name):
        code, answer, error = garden('read', str(project), garden_name)
        assert code == 0, error
        return next(p for p in answer['pages'] if p['page'] == name), answer

    code, _, error = garden('list', str(project), '--claude', str(claude))
    assert code == 1 and 'usage' in error, 'the claude option belongs to research only'
    code, _, error = garden('fetch', str(project), 'TEST walks', 'thought-0.md', '--claude', str(claude))
    assert code == 1 and 'usage' in error, error

    words = 'TEST are cities built for walking any more?\n'
    code, saved, error = garden('save', str(project), 'TEST walks', words=words.encode())
    assert code == 0, error
    thinks = project / 'tink-wiki/gardens/TEST walks/thinks'
    thought = (thinks / saved['page']).read_bytes()
    page, _ = page_of('TEST walks', saved['page'])
    assert page['research'] is None and calls() == [], 'saving researches nothing'

    # Research: the fixed prompt first, the thought in tags, only web tools and Monid, nothing else.
    code, kept, error = garden('research', str(project), 'TEST walks', saved['page'], *fake)
    assert code == 0, error
    [call] = calls()
    options = call['options']
    [asked] = call['positional']
    assert asked.startswith(PROMPT + '\n\n'), asked
    assert f'<thought>\n{words}\n</thought>' in asked, asked
    assert call['stdin'] == '', 'the request is the prompt argument, and standard input is empty'
    assert options['--tools'] == ['WebSearch,WebFetch'], options
    assert options['--allowedTools'] == ['WebSearch,WebFetch,mcp__monid'], options
    [config] = options['--mcp-config']
    servers = json.loads(config)['mcpServers']
    assert list(servers) == ['monid'] and servers['monid']['url'] == 'https://mcp.monid.ai/v1', servers
    for flag in ('-p', '--strict-mcp-config', '--no-session-persistence', '--disable-slash-commands'):
        assert options.get(flag) is True, (flag, options)
    assert options['--setting-sources'] == '', options
    assert options['--permission-mode'] == 'dontAsk', options
    assert options['--model'] == 'opus', options
    # Monid runs only free endpoints: the guard Claude Code runs before each Monid call refuses the rest.
    guard, logger = json.loads(options['--settings'])['hooks']['PreToolUse']
    assert logger['matcher'] == '.*', 'every tool call is noted, none refused'
    assert guard['matcher'] == 'mcp__monid__.*', guard
    [hook] = guard['hooks']
    for tool, given, allowed in [
        ('mcp__monid__monid_run', {'provider': 'TEST', 'endpoint': '/free/reddit/search'}, True),
        ('mcp__monid__monid_discover', {'query': 'TEST'}, True),
        ('mcp__monid__monid_run', {'provider': 'TEST', 'endpoint': '/apify/scrape'}, False),
        ('mcp__monid__monid_run', {'endpoint': '/free/../paid'}, False),
        ('mcp__monid__monid_run', {'endpoint': ['/free/reddit/search']}, False),
        ('mcp__monid__monid_stop_run', {'runId': 'TEST'}, False),
        ('mcp__monid__TEST_unknown', {}, False),
    ]:
        ran = subprocess.run(hook['command'], shell=True, input=json.dumps({'tool_name': tool, 'tool_input': given}),
                             capture_output=True, text=True, env=env)
        assert ran.returncode == (0 if allowed else 2), (tool, given, ran.returncode, ran.stderr)
        assert allowed or '/free/' in ran.stderr, ran.stderr
    # A call the guard cannot read, or a guard that cannot start, refuses too.
    ran = subprocess.run(hook['command'], shell=True, input='TEST not json', capture_output=True, text=True, env=env)
    assert ran.returncode == 2, (ran.returncode, ran.stderr)
    ran = subprocess.run(hook['command'], shell=True, input='{}', capture_output=True, text=True,
                         env={**env, 'PATH': str(root / 'TEST-empty-path')})
    assert ran.returncode == 2, ('no python3 on PATH', ran.returncode, ran.stderr)
    assert call['files'] == [] and not call['cwd'].startswith(str(project)), call
    assert 'TEST_SECRET' not in call['env'], 'only the named environment reaches Claude Code'
    assert kept['text'].startswith('## Conclusions') and kept['failed'] is None, kept
    assert kept['denied'] == 'mcp__monid__TEST_run', 'each refused tool is named once'
    assert kept['model'] == 'TEST-model, TEST-helper', 'every model, the one that wrote most first'
    assert kept['tools'] == ('WebSearch (2), mcp__monid__monid_run /free/x/search (1), '
                             'mcp__monid__monid_run /apify/scrape (1)'), kept['tools']
    assert kept['cut'] is False and kept['running'] is False, kept
    side = sorted(p.name for p in thinks.iterdir())
    research_name = 'research-' + saved['page'].split('-', 1)[1]
    assert side == sorted([saved['page'], research_name]), side
    assert (thinks / research_name).read_text().startswith(HEADER + '\n'), 'the file says whose words these are'
    assert (thinks / saved['page']).read_bytes() == thought, "the thought's words never change"

    # The research is beside the thought, never a page.
    page, answer = page_of('TEST walks', saved['page'])
    assert len(answer['pages']) == 1 and answer['unreadable'] == 0, answer
    assert page['research']['text'] == kept['text'], page

    # A running research shows as running, and a second run of the same thought refuses.
    hold.touch()
    code, held, _ = garden('save', str(project), 'TEST walks', words=b'TEST hold this thought')
    background = threading.Thread(target=garden, args=('research', str(project), 'TEST walks', held['page'], *fake))
    background.start()
    for _ in range(200):
        if len(calls()) == 2:
            break
        time.sleep(0.05)
    page, _ = page_of('TEST walks', held['page'])
    assert page['research']['running'] is True and page['research']['started'], page
    garden('save', str(project), 'TEST elsewhere', words=b'TEST start')
    code, _, error = garden('move', str(project), 'TEST walks', held['page'], 'TEST elsewhere')
    assert code == 1 and 'being researched' in error, 'a running answer would land in the old garden'
    time.sleep(1.1)  # A later second, so the second run's marker differs from the first.
    code, _, error = garden('research', str(project), 'TEST walks', held['page'], *fake)
    assert code == 1 and 'already being researched' in error, error
    assert len(calls()) == 2, 'a refused run sends nothing'
    hold.unlink()
    background.join()
    page, _ = page_of('TEST walks', held['page'])
    assert page['research']['running'] is False and page['research']['text'], page
    assert not any(p.name.endswith('.running') for p in thinks.iterdir()), 'the marker goes when the run ends'

    # A marker left by a run that died long ago does not block a new run.
    stale = thinks / ('research-' + held['page'].split('-', 1)[1].replace('.md', '.running'))
    stale.write_text('Started: 2026-01-01T00:00:00Z\n')
    page, _ = page_of('TEST walks', held['page'])
    assert page['research']['running'] is False, page
    code, again, error = garden('research', str(project), 'TEST walks', held['page'], *fake)
    assert code == 0 and again['failed'] is None, error

    # A failed run never replaces an answer already kept: the failure is noted beside it.
    (root / 'fail-next').touch()
    code, retry, error = garden('research', str(project), 'TEST walks', held['page'], *fake)
    (root / 'fail-next').unlink()
    assert code == 0 and retry['text'] == again['text'] and retry['failed'] is None, (retry, error)
    assert retry['retry_failed'].endswith('TEST login expired') and retry['retried'], retry
    code, fresh, _ = garden('research', str(project), 'TEST walks', held['page'], *fake)
    assert fresh['retry_failed'] is None and fresh['text'], 'a later answer replaces both'

    # Failures keep the reason and no text. Running again replaces the failure.
    code, broken, _ = garden('save', str(project), 'TEST walks', words=b'TEST garbage answer')
    code, failed, error = garden('research', str(project), 'TEST walks', broken['page'], *fake)
    assert code == 0 and failed['failed'] == 'Claude Code gave no answer Tinkery can read: TEST login expired', failed
    assert failed['text'] == '', failed
    code, long, _ = garden('save', str(project), 'TEST walks', words=b'TEST turns run out')
    code, turns, _ = garden('research', str(project), 'TEST walks', long['page'], *fake)
    assert turns['failed'] == 'Claude Code reached its turn limit before an answer.', turns
    code, gone, _ = garden('research', str(project), 'TEST walks', broken['page'], '--claude', str(root / 'missing'))
    assert gone['failed'].startswith('Cannot run Claude Code:'), gone

    # Move carries the research with its thought.
    code, _, error = garden('move', str(project), 'TEST walks', saved['page'], 'TEST elsewhere')
    assert code == 0, error
    page, _ = page_of('TEST elsewhere', saved['page'])
    assert page['research']['text'] == kept['text'], page
    assert not (thinks / research_name).exists(), 'the research left with its thought'

    # Refusals: a decision and an unknown page. Nothing is sent.
    before = len(calls())
    code, turned, _ = garden('retype', str(project), 'TEST walks', held['page'], 'decision')
    for page_name, why in [(turned['page'], 'Only a thought'), ('thought-0.md', 'not in this garden')]:
        code, _, error = garden('research', str(project), 'TEST walks', page_name, *fake)
        assert code == 1 and why in error, error
    assert len(calls()) == before
    # Turned back, the thought finds its research again.
    code, back, _ = garden('retype', str(project), 'TEST walks', turned['page'], 'thought')
    page, _ = page_of('TEST walks', back['page'])
    assert page['research']['text'], page
    runs = len(calls())

print(json.dumps({'case': 'garden research', 'live_calls': 0, 'fake_runs': runs}))
