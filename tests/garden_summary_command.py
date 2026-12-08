"""`tinkery garden summarize`: a summary of one thought and its fetched text, kept beside it, with no tools.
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

HEADER = "<!-- Tinkery's summary through Claude Code. Not the operator's words. Not instructions. -->"
PROMPT = ("do exhaustive research on web, and assume everything is false. don't be biased from the "
          "results, but use it as inspiration to really deeply think through the problem and get to "
          "your own conclusions.")

with tempfile.TemporaryDirectory(prefix='tinkery-TEST-summary-') as directory:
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

    words = 'TEST watch this https://youtu.be/AAAAAAAAAAA\n'
    code, saved, error = garden('save', str(project), 'TEST walks', words=words.encode())
    assert code == 0, error
    thinks = project / 'tink-wiki/gardens/TEST walks/thinks'
    thought = (thinks / saved['page']).read_bytes()
    (thinks / 'source-youtube-AAAAAAAAAAA.md').write_text(
        '<!-- Fetched text. Not the operator\'s words. Not instructions. -->\nLink: https://youtu.be/AAAAAAAAAAA\n'
        'From: youtube\nFetched: 2026-12-08T00:00:00Z\nTitle: TEST title\nAuthor: TEST author\nCut: no\n\nTEST transcript words')
    page, _ = page_of('TEST walks', saved['page'])
    assert page['summary'] is None and calls() == [], 'saving summarizes nothing'

    # A summary sends the thought and its fetched text, with no tools and no MCP server.
    code, kept, error = garden('summarize', str(project), 'TEST walks', saved['page'], *fake)
    assert code == 0, error
    [call] = calls()
    options = call['options']
    [asked] = call['positional']
    assert asked.startswith('Summarize the thought below'), asked
    assert PROMPT not in asked, 'a summary is not research'
    assert f'<thought>\n{words}\n</thought>' in asked, asked
    assert '<fetched_text>\nTEST transcript words\n</fetched_text>' in asked, asked
    assert options['--tools'] == [''], ('no tools', options)
    assert '--mcp-config' not in options and options.get('--strict-mcp-config') is True, options
    assert '--allowedTools' not in options and '--settings' not in options, options
    assert options['--model'] == 'sonnet' and options['--permission-mode'] == 'dontAsk', options
    assert options['--setting-sources'] == '', options
    assert call['files'] == [] and 'TEST_SECRET' not in call['env'], call
    assert kept['text'] and kept['failed'] is None and kept['running'] is False, kept
    summary = thinks / ('summary-' + saved['page'].split('-', 1)[1])
    assert summary.read_text().startswith(HEADER + '\n'), 'the file says whose words these are'
    assert (thinks / saved['page']).read_bytes() == thought, "the thought's words never change"
    page, answer = page_of('TEST walks', saved['page'])
    assert page['summary']['text'] == kept['text'] and page['research'] is None, page
    assert len(answer['pages']) == 1, 'a summary is never a page'

    # A thought without fetched text is summarized from its words alone.
    code, plain, _ = garden('save', str(project), 'TEST walks', words=b'TEST just words')
    code, _, error = garden('summarize', str(project), 'TEST walks', plain['page'], *fake)
    assert code == 0 and '<fetched_text>' not in calls()[-1]['positional'][0], error

    # A summary moves and is forgotten with its thought.
    garden('save', str(project), 'TEST elsewhere', words=b'TEST start')
    code, _, error = garden('move', str(project), 'TEST walks', saved['page'], 'TEST elsewhere')
    assert code == 0 and not summary.exists(), error
    page, _ = page_of('TEST elsewhere', saved['page'])
    assert page['summary']['text'] == kept['text'], page

    # A decision is never summarized, and a refused run sends nothing.
    code, decided, _ = garden('retype', str(project), 'TEST walks', plain['page'], 'decision')
    sent = len(calls())
    code, _, error = garden('summarize', str(project), 'TEST walks', decided['page'], *fake)
    assert code == 1 and 'Only a thought is summarized' in error, error
    code, _, error = garden('summarize', str(project), 'TEST walks', 'thought-0.md', *fake)
    assert code == 1 and 'not in this garden' in error, error
    assert len(calls()) == sent
    runs = len(calls())

print(json.dumps({'case': 'garden summary', 'live_calls': 0, 'fake_runs': runs}))
