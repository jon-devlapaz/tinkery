"""`tinkery seed new|show|step` (#845): a goal to a verified seed with no screen and no keystrokes.

A stub Pi, real Rust ledger sessions in TEST roots, no model calls. One journey runs human and agent
declared; short cases cover the refusals that keep each command one explicit, budgeted action.
"""
import hashlib, json, os, tempfile
from pathlib import Path

import session_fixture as helper
import test_launch as subprocess
from shape_answer_terminal import BINARY, GOAL, HOST, QUESTION, SEED, make


class Run:
    def __init__(self, directory, replies, budget=4, agent=False):
        self.cwd = Path(directory).resolve()
        host = self.cwd / 'pi'
        host.write_text(HOST)
        host.chmod(0o755)
        # The stub's citations: README.md:3 for the question, src/main.rs:12 for the seed.
        (self.cwd / 'README.md').write_text('# TEST\n\nLocal only.\n')
        (self.cwd / 'src').mkdir()
        (self.cwd / 'src/main.rs').write_text('\n' * 11 + 'TEST refusal path\n')
        (self.cwd / 'shape-replies.json').write_text(json.dumps(list(replies)))
        (self.cwd / 'goal.txt').write_text(GOAL)
        self.sessions = self.cwd / 'TEST-sessions'
        self.options = ['--seed-session-root', str(self.sessions), '--record-root', str(self.cwd / 'TEST-records')]
        self.drafting = ['--shape-pi', '--model', 'test/model', '--pi-command', str(host), '--shape-budget', str(budget)]
        self.options += ['--operator', 'agent' if agent else 'human']

    def seed(self, *args, drafting=True, options=None, home=None):
        """One command with no terminal: stdin is closed and both outputs are pipes."""
        env = subprocess.environment({**os.environ, 'TINKERY_TEST_DIR': str(self.cwd)})
        if home:
            env['HOME'] = str(home)
        options = self.options if options is None else options
        return subprocess.run([str(BINARY), *options, *(self.drafting if drafting else []), 'seed', *args],
                              cwd=self.cwd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, timeout=60)

    def ok(self, *args, **kwargs):
        result = self.seed(*args, **kwargs)
        assert result.returncode == 0, (args, result.stderr.decode())
        return result.stdout.decode()

    def refused(self, why, *args, **kwargs):
        result = self.seed(*args, **kwargs)
        assert result.returncode != 0 and not result.stdout, (args, result.stdout.decode())
        assert why in result.stderr.decode(), result.stderr.decode()

    def calls(self):
        path = self.cwd / 'shape-calls.jsonl'
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def files(self):
        return {str(p): p.read_bytes() for p in self.sessions.rglob('*') if p.is_file() and p.name != '.writer.lock'}


def journey(agent):
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        # #931: the draft chose a default instead of asking, so the operator must see it listed.
        assumed = {'text': 'TEST refusals use plain text', 'why': 'TEST either format shows the same refusal'}
        run = Run(directory, [QUESTION, {**SEED, 'assumed': [assumed]}], agent=agent)
        session = run.ok('new', 'goal.txt', 'TEST issue 845', drafting=False).strip()
        ledger = helper.load(Path(session))
        goal = next(node for node in ledger['nodes'] if node['id'] == 'goal')
        assert ledger['goal'] == GOAL and goal['answer'] == GOAL, 'The goal words changed'
        assert any(e['observed'] == GOAL for e in goal['evidence']), 'The original words were not kept'
        assert 'TEST issue 845' in goal['authority_source']
        assert 'nobody typed confirm' in goal['authority_source'], 'A command save claimed a typed confirm'
        assert (goal['authority'] == 'user') != agent, 'An agent save was recorded as the operator'
        assert ledger['draft']['outcome'] == 'Refusals never show private text.'

        shown = json.loads(run.ok('show', session, drafting=False))
        assert shown['goal'] == GOAL and shown['now']['stage'] == 'waiting'

        # Both probes are asked without a model; neither has a suggestion to delegate.
        asked = json.loads(run.ok('step', session, 'look'))['now']
        assert asked['stage'] == 'question' and asked['id'] == 'probe-real-sample' and asked['suggestion'] is None
        run.refused('no suggestion to delegate', 'step', session, 'delegate')
        # #952: "no sample" means nobody observed the need, so Shape asks who needs it, still without a model.
        asked = json.loads(run.ok('step', session, 'answer', 'TEST eval: no sample'))['now']
        assert asked['id'] == 'unobserved-need' and asked['suggestion'] is None, asked
        asked = json.loads(run.ok('step', session, 'answer', 'TEST nobody asked; build it to learn'))['now']
        assert asked['id'] == 'probe-pre-mortem'
        assert run.calls() == [], 'A probe called a model'

        # The first model step asks a grounded question; delegation accepts its suggestion.
        asked = json.loads(run.ok('step', session, 'answer', 'skip'))['now']
        assert asked['question'] == QUESTION['question'] and asked['suggestion'] == QUESTION['suggestion']
        assert asked['found'], 'The finding behind the question is missing'
        draft = json.loads(run.ok('step', session, 'delegate'))['now']
        assert draft['stage'] == 'draft' and draft['revision'] == 'r1'
        seed = (Path(session) / 'seed-contract.md').read_text()
        assert draft['text'] == seed and draft['sha256'] == hashlib.sha256(seed.encode()).hexdigest()
        assert f"- {assumed['text']} (why: {assumed['why']})" in seed, 'The drafted default is not in the Tink'
        listed = json.loads(run.ok('show', session, drafting=False))
        assert listed['open'] == [], 'A draft still has a gray item open'
        decided = listed['decided_without_you']
        assert {'what': assumed['text'], 'why': assumed['why'], 'authority': 'assumed'} in decided, decided
        delegated = [d for d in decided if d['what'] == QUESTION['label']]
        assert delegated and delegated[0]['authority'] == 'delegated', decided
        assert all(d['authority'] != 'user' for d in decided), 'An operator answer was listed as decided without them'
        # #931: a question Shape asked and nobody but the operator may settle stays gray.
        # An agent's answer to who needs it is not the operator's, so it stays gray too.
        unobserved = ['Unobserved need'] if agent else []
        assert [g['label'] for g in listed['gray']] == unobserved + [QUESTION['label']], listed['gray']
        assert 'Unknown: nobody has observed this need.' in seed, 'The Tink states the unobserved need as fact'
        shown = listed['now']
        assert shown['risks'] == draft['risks']
        cases = ['Drafting step guess:', 'Must fail: TEST wrong output must fail',
                 '  Check: Refusals never show private text.']
        start = shown['risks'].index(cases[0])
        assert shown['risks'][start:start + len(cases)] == cases
        assert len(run.calls()) == 2

        # Confirming names the bytes that were read; anything else confirms nothing.
        before = run.files()
        run.refused('not the current draft', 'step', session, 'confirm', 'a' * 64)
        run.refused('usage:', 'step', session, 'confirm')
        run.refused('does not fit', 'step', session, 'look')
        route = shown.get('revise', '')
        assert all(label in route for label in ('--home', '--seed-session-root', 'Shape', 'F1', 'Revise the draft')), shown
        assert 'same project folder' in route, route
        assert 'Session:' in route and route.index('Session:') < route.index('Revise the draft'), route
        assert 'DIR' in route and 'Esc twice' in route, route
        for drafting in [False, True]:
            run.refused(route, 'step', session, 'answer', 'Change the refusal text.', drafting=drafting)
        assert run.files() == before, 'A refused command wrote to the session'
        # Confirming calls no model, so it needs no drafting options; the record names the command.
        ready = json.loads(run.ok('step', session, 'confirm', draft['sha256'], drafting=False))['now']
        assert ready == {'stage': 'ready', 'revision': 'r1', 'ended': False}
        confirmed = json.loads((Path(session) / 'seed-confirmation.json').read_text())
        assert confirmed['source'] == f'tinkery seed step confirm {draft["sha256"]}', confirmed
        # #1055: a headless confirm names the command it ran and claims no terminal typing.
        assert 'typed confirm' not in json.dumps(confirmed), confirmed
        # Look and answer were commands too: no session file claims typing at a terminal.
        typed = [f.name for f in Path(session).rglob('*') if f.is_file()
                 and 'typed confirm at this terminal' in f.read_text(errors='replace')]
        assert not typed, f'A headless step claimed terminal typing in {typed}'
        if agent:
            action = confirmed['actor']['action']
            assert 'tinkery seed step confirm' in action, confirmed
            # The same action reaches the contract's confirmation line and the ledger's confirm event.
            confirmed_by = [line for line in (Path(session) / 'seed-contract.md').read_text().splitlines()
                            if line.startswith('Confirmed by:')]
            assert len(confirmed_by) == 1 and action in confirmed_by[0], confirmed_by
            assert 'typed confirm' not in confirmed_by[0], confirmed_by
            assert action in (Path(session) / 'ledger.json').read_text(), 'The ledger lacks the headless action'
        assert helper.status(Path(session))['handoff']['verified']
        assert json.loads(run.ok('show', session, drafting=False))['contract'].encode() == (Path(session) / 'seed-contract.md').read_bytes()
        assert len(run.calls()) == 2, 'Confirming called a model'
        print(f'seed command journey passed: {"agent" if agent else "human"}, 6 commands, 2 stub calls, decided-without-you listed, verified seed')


def no_gray():
    """A draft that asked no model question has nothing gray; the fixed probes never count."""
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        run = Run(directory, [SEED], agent=True)
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.ok('step', session, 'look')
        run.ok('step', session, 'answer', 'TEST sample: one fixture line')
        draft = json.loads(run.ok('step', session, 'answer', 'skip'))
        assert draft['now']['stage'] == 'draft', draft['now']
        assert draft['gray'] == [], draft['gray']
        assert len(draft['decided_without_you']) == 2, 'The two probe answers are not listed'
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        # A question the operator answered in their own words is settled, so it is not gray.
        run = Run(directory, [QUESTION, SEED])
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.ok('step', session, 'look')
        run.ok('step', session, 'answer', 'TEST sample: one fixture line')
        assert json.loads(run.ok('step', session, 'answer', 'skip'))['now']['stage'] == 'question'
        draft = json.loads(run.ok('step', session, 'answer', 'TEST plain text refusals'))
        assert draft['now']['stage'] == 'draft', draft['now']
        assert draft['gray'] == [], draft['gray']
        print('seed command no-gray passed: probes only and an operator answer, 1 and 2 stub calls, empty gray')


def relayed():
    """#914: the operator's words relayed by an agent are their own answer, so nothing stays gray."""
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        run = Run(directory, [QUESTION, SEED], agent=True)
        relay = run.cwd / 'TEST-relay.json'
        relay.write_text(json.dumps({'words': 'TEST plain text refusals', 'where': 'TEST project thread'}))
        bad = run.cwd / 'TEST-bad-relay.json'
        bad.write_text(json.dumps({'words': 'TEST plain text refusals'}))
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.ok('step', session, 'look')
        run.ok('step', session, 'answer', 'TEST sample: one fixture line')
        assert json.loads(run.ok('step', session, 'answer', 'skip'))['now']['stage'] == 'question'
        before = run.files()
        run.refused('--relayed must name', 'step', session, 'answer', '--relayed', str(bad))
        # A missing FILE is a usage error, never the answer "--relayed".
        run.refused('usage:', 'step', session, 'answer', '--relayed')
        assert run.files() == before, 'A malformed relay wrote to the session'
        draft = json.loads(run.ok('step', session, 'answer', '--relayed', str(relay)))
        assert draft['now']['stage'] == 'draft', draft['now']
        assert draft['gray'] == [], draft['gray']
        assert all(d['what'] != QUESTION['label'] for d in draft['decided_without_you']), draft['decided_without_you']
        node = next(n for n in helper.load(Path(session))['nodes'] if n.get('label') == QUESTION['label'])
        assert node['answer'] == 'TEST plain text refusals' and node['authority'] == 'user', node
        assert 'relayed by the agent from TEST project thread' in node['authority_source'], node
        assert 'origin unverified' in node['authority_source'], node
        digest = hashlib.sha256(relay.read_bytes()).hexdigest()
        assert any(digest in e.get('observed', '') and 'typed at TEST project thread' in e['observed']
                   for e in node['evidence']), 'The relay file or its place is not named'
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        # A human at the terminal types their own words; a relay is only for an agent.
        run = Run(directory, [QUESTION, SEED])
        relay = run.cwd / 'TEST-relay.json'
        relay.write_text(json.dumps({'words': 'TEST words', 'where': 'TEST thread'}))
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.ok('step', session, 'look')
        run.ok('step', session, 'answer', 'TEST sample: one fixture line')
        run.ok('step', session, 'answer', 'skip')
        before = run.files()
        run.refused('launch with --operator agent', 'step', session, 'answer', '--relayed', str(relay))
        assert run.files() == before, 'A human relay wrote to the session'
    print('seed command relayed passed: relayed words settle as the operator, clear gray, name the file; human and malformed relays refused')


def commandless():
    """#936: a draft check that confirmation would refuse is refused when drafted, never saved."""
    provisional = {'statement': 'Refusals never show private text.', 'kind': 'provisional', 'source': 'TEST goal',
                   'expect': 'no private text in refusals', 'cwd': '.', 'missing': 'tests/test_refusal.py does not exist yet'}
    broken = {**SEED, 'checks': [provisional]}
    fixed = {**SEED, 'checks': [{**provisional, 'cmd': 'python3 tests/test_refusal.py'}]}
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        run = Run(directory, [broken, fixed], agent=True)
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.ok('step', session, 'look')
        run.ok('step', session, 'answer', 'TEST sample: one fixture line')
        before = run.files()
        run.refused('check 1: Missing command', 'step', session, 'answer', 'skip')
        assert not (Path(session) / 'seed-contract.md').exists(), 'A commandless check was saved as a draft'
        draft = json.loads(run.ok('step', session, 'look'))['now']
        assert draft['stage'] == 'draft', draft
        ready = json.loads(run.ok('step', session, 'confirm', draft['sha256'], drafting=False))['now']
        assert ready['stage'] == 'ready', ready
        assert before != run.files() and len(run.calls()) == 2
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        # A judge check without how_to_judge would stop confirmation the same way.
        judge = {k: v for k, v in SEED['checks'][0].items() if k != 'how_to_judge'}
        run = Run(directory, [{**SEED, 'checks': [judge]}], agent=True)
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.ok('step', session, 'look')
        run.ok('step', session, 'answer', 'TEST sample: one fixture line')
        run.refused('check 1: Missing manual steps', 'step', session, 'answer', 'skip')
        assert not (Path(session) / 'seed-contract.md').exists(), 'A judge check without steps was saved'
    print('seed command commandless passed: checks confirmation would refuse are refused when drafted; a fixed retry confirms; 3 stub calls')


def refusals():
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        run = Run(directory, [QUESTION], budget=0)
        (run.cwd / 'empty.txt').write_text(' \n')
        run.refused('The goal is empty', 'new', 'empty.txt', drafting=False)
        run.refused('Cannot read the goal file', 'new', 'missing.txt', drafting=False)
        # No screen shows who is acting, so an undeclared write is refused, and an option is no origin.
        undeclared = run.options[:-2]
        for args in [('new', 'goal.txt'), ('step', 'TEST-missing', 'look')]:
            result = run.seed(*args, options=undeclared)
            assert result.returncode != 0 and b'need --operator' in result.stderr, result.stderr.decode()
        run.refused('usage:', 'new', 'goal.txt', '--operator', drafting=False)
        assert not run.sessions.exists(), 'A refused goal created a session'
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.refused('This step needs drafting', 'step', session, 'look', drafting=False)
        # `show` only reads: with no options and a legacy sessions folder in HOME, it moves nothing.
        legacy = run.cwd / 'TEST-home/.local/share/seed-me/sessions'
        legacy.mkdir(parents=True)
        result = run.seed('show', session, drafting=False, options=[], home=run.cwd / 'TEST-home')
        assert result.returncode == 0 and json.loads(result.stdout)['goal'] == GOAL, result.stderr.decode()
        assert legacy.is_dir() and not (run.cwd / 'TEST-home/.local/share/tinkery').exists(), 'show changed HOME'
        # The probes need no model, so a zero allowance still asks them, then stops at the first call.
        run.ok('step', session, 'look')
        before = run.files()
        run.refused('No drafting responses are left', 'step', session, 'answer', 'TEST sample: one fixture line')
        run.refused('The answer is empty', 'step', session, 'answer', ' ')
        assert run.files() == before and run.calls() == [], 'A refused step wrote or called a model'
        print('seed command refusals passed: empty goal, undeclared operator, no drafting, zero budget, empty answer; zero stub calls')


def readings():
    """#942: a draft that would pick one of two readings asks it instead; only the operator clears it."""
    reading = {'chosen': 'TEST ask before erasing.', 'other': 'TEST erase and offer undo',
               'why': 'TEST a confirm step and an undo build different things'}
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        # The redraft cites the finding already saved, so it adds none; a reused id would be refused.
        run = Run(directory, [{**SEED, 'readings': [reading]}, {**SEED, 'found': []}], agent=True)
        relay = run.cwd / 'TEST-relay.json'
        relay.write_text(json.dumps({'words': 'TEST erase and offer undo', 'where': 'TEST project thread'}))
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.ok('step', session, 'look')
        run.ok('step', session, 'answer', 'TEST sample: one fixture line')
        asked = json.loads(run.ok('step', session, 'answer', 'skip'))
        now = asked['now']
        assert now['stage'] == 'question', now
        assert now['question'] == ('The goal reads two ways that build different things: '
                                   '"TEST ask before erasing" or "TEST erase and offer undo". Which one?'), now
        assert now['suggestion'] is None, 'The draft chose for the operator'
        assert [g['label'] for g in asked['gray']] == ['Which reading of the goal to build']
        assert not (Path(session) / 'seed-contract.md').exists(), 'The draft that picked a reading was saved'
        run.refused('no suggestion to delegate', 'step', session, 'delegate')
        draft = json.loads(run.ok('step', session, 'answer', '--relayed', str(relay)))
        assert draft['now']['stage'] == 'draft', draft['now']
        assert draft['gray'] == [], draft['gray']
        assert len(run.calls()) == 2
    print('seed command readings passed: a listed reading is asked with no suggestion, stays gray, clears on the operator\'s words; 2 stub calls')


def question_options():
    """A fresh process must recover the question and its options as separate values."""
    choices = [{'choice': 'Private', 'tradeoff': 'needs permission', 'undo': 'cheap'},
               {'choice': 'Public', 'tradeoff': 'others can keep copies', 'undo': 'hard'}]
    shown_options = ['Option A: Private; needs permission. Undo cost: cheap.',
                     'Option B: Public; others can keep copies. Undo cost: hard.']
    question = {**QUESTION, 'question': 'Which label do you use?\nAgainst: is written on the box.\n'
                                       'Against my suggestion: is another label.',
                'options': choices, 'against': 'Both labels appear on the box.'}
    malformed = {'choice': 'Unknown', 'tradeoff': 'no undo cost given'}
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-question-options-') as directory:
        invalid_pairs = [[choices[1], malformed], [*choices, malformed], [choices[1]]]
        literal = '\n'.join(['  What is printed below?', *shown_options, 'Against my suggestion: printed words.', ''])
        replies = [{**question, 'options': pair} for pair in invalid_pairs]
        plain_question = {**QUESTION, 'question': literal}
        plain_replies = [plain_question, {**plain_question, 'options': []}]
        replies.extend([question, *plain_replies])
        run = Run(directory, replies, agent=True)
        session = make(run.sessions, question=False, operator='agent')
        before = run.files()
        for _ in invalid_pairs:
            refused = run.seed('step', session, 'look')
            assert refused.returncode and not refused.stdout, refused.stdout.decode()
            assert 'options' in refused.stderr.decode().lower(), refused.stderr.decode()
            assert QUESTION['suggestion'] not in refused.stderr.decode()
            assert run.files() == before, 'A malformed question changed the saved session'
            assert json.loads(run.ok('show', session, drafting=False))['now']['stage'] == 'waiting'
        step = run.seed('step', session, 'look')
        assert step.returncode == 0, step.stderr.decode()
        suggestion = QUESTION['suggestion'].encode()
        assert suggestion not in step.stdout and suggestion not in step.stderr, (step.stdout, step.stderr)
        now = json.loads(run.ok('show', session, drafting=False))['now']
        assert now['question'] == question['question'], now
        assert now['hard_to_undo'] is True and now['suggestion'] is None, now
        assert now['options'] == shown_options and now['against'] == question['against'], now
        for _ in plain_replies:
            plain = make(run.sessions, question=False, operator='agent')
            run.ok('step', plain, 'look')
            now = json.loads(run.ok('show', plain, drafting=False))['now']
            assert now['question'] == literal and now['options'] == [] and now['against'] is None, now
            assert now['hard_to_undo'] is False and now['suggestion'] == QUESTION['suggestion'], now
        assert len(run.calls()) == len(replies), 'Reading a saved question called the model'

    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-legacy-options-') as directory:
        run = Run(directory, [], budget=0, agent=True)
        session = make(run.sessions, operator='agent')
        ask = 'Which label is missing?'
        literal = ask + '\nOption A: is printed on the box.'
        old = '\n'.join([ask, *shown_options, 'Against my suggestion: TEST old case.'])
        for recorded, prompt, options, against in [(old, ask, shown_options, 'TEST old case.'),
                                                    (literal, literal, [], None)]:
            saved = helper.load(session)
            state = helper.editable(saved)
            current = next(n for n in state['nodes'] if n['id'] == state['current_question'])
            current['question'] = recorded
            helper.publish(session, state, saved['version'], 'TEST historical question format')
            before = run.files()
            now = json.loads(run.ok('show', session, drafting=False))['now']
            assert now['question'] == prompt and now['options'] == options and now['against'] == against, now
            assert now['hard_to_undo'] == bool(options), now
            assert run.files() == before and not run.calls(), 'Reading legacy question text wrote or called'
    print('seed command question options passed: malformed replies refused, exact questions and legacy choices preserved')


def capped():
    """#950: a reply on the last allowed response is kept even when Pi exits slowly; tool calls are not."""
    for stops, linger, kept in [(['toolUse', 'toolUse', 'stop'], 4, True), (['toolUse'] * 3, 30, False)]:
        with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
            run = Run(directory, [{'TEST_SESSION': stops, 'linger': linger, 'reply': QUESTION}], budget=3, agent=True)
            session = run.ok('new', 'goal.txt', drafting=False).strip()
            run.ok('step', session, 'look')
            run.ok('step', session, 'answer', 'TEST sample: one fixture line')
            if kept:
                now = json.loads(run.ok('step', session, 'answer', 'skip'))['now']
                assert now['question'] == QUESTION['question'], now
            else:
                run.refused('Pi was stopped at the drafting response limit after 3 model responses. No reply was kept.',
                            'step', session, 'answer', 'skip')
                assert json.loads(run.ok('show', session, drafting=False))['now']['stage'] == 'waiting'
    print('seed command cap passed: a final reply on the 3rd of 3 responses is kept after a 4 s exit; 3 tool calls are stopped')


def launcher_form():
    """The installed launcher adds --home to every command; --sdlc-root names what a step reads."""
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        run = Run(directory, [QUESTION], budget=0, agent=True)
        checkout = run.cwd / 'TEST-checkout'
        checkout.mkdir()
        subprocess.run(['git', 'init', '-q', str(checkout)], env=subprocess.environment(), check=True)
        launcher = ['--home', *run.options]
        session = run.ok('new', 'goal.txt', drafting=False, options=launcher).strip()
        result = run.seed('step', session, 'look', options=[*launcher, '--sdlc-root', str(checkout)])
        assert result.returncode == 0, result.stderr.decode()
        assert f'A model step reads only this folder: {checkout}' in result.stderr.decode(), result.stderr.decode()
        result = run.seed('step', session, 'answer', 'TEST sample: calc.py', options=[*run.options, '--sdlc-root', str(checkout)])
        assert result.returncode != 0 and b'No drafting responses are left' in result.stderr, result.stderr.decode()
        run.refused('no longer verified ready', 'start', session, drafting=False,
                    options=[*launcher, '--sdlc-root', str(checkout), '--worker-model', 'test/model:off', '--worker-responses', '1'])
        assert run.calls() == [], 'A launcher-form command called a model'
        print('seed command launcher form passed: --home accepted by new, step and start; --sdlc-root names the folder read')


DISTILLED = json.dumps({
    'found': [{'fact': 'TEST refusal path is printed here', 'where': 'src/main.rs:12'}],
    'checks': [
        {'covers': 'D1', 'kind': 'cmd', 'cmd': 'python3 -m unittest tests/test_refusals.py', 'adds_test': 'tests/test_refusals.py',
         'proves': 'a refusal prints no private text', 'failure_case': 'a refusal echoes the private words', 'catches_risk': True},
        {'covers': 'M1', 'kind': 'judge', 'proves': 'read the saved words beside what was typed', 'failure_case': 'a word changed'},
        {'covers': 'N1', 'kind': 'judge', 'proves': 'no agent process starts', 'failure_case': 'an agent starts'},
    ],
    'assumed': ['TEST default: plain text output'],
    'summary': {'builds': 'TEST status line', 'not_built': 'TEST nothing else', 'first_slice': 'TEST the refusal test',
                'unknowns': 'TEST none', 'affects': 'TEST the terminal'},
})


def distilled():
    """--shape-distilled: a small reply becomes a draft through today's gates, and confirms and verifies."""
    with tempfile.TemporaryDirectory(prefix='tinkery-TEST-seed-command-') as directory:
        run = Run(directory, [DISTILLED])
        run.drafting = [*run.drafting, '--shape-distilled']
        session = run.ok('new', 'goal.txt', drafting=False).strip()
        run.ok('step', session, 'look')
        run.ok('step', session, 'answer', 'TEST sample: one fixture line')
        draft = json.loads(run.ok('step', session, 'answer', 'A refusal leaks the words.'))
        assert draft['now']['stage'] == 'draft', draft['now']
        checks = json.loads(run.ok('checks', session, drafting=False))
        statements = [c['statement'] for c in checks]
        assert statements == ['Refusals never show private text.', 'Must: Keep my words.', 'Must not: Run agents.'], statements
        seed = (Path(session) / 'seed-contract.md').read_text()
        assert '- Risk: "A refusal leaks the words". Check: Refusals never show private text.' in seed, seed
        assert len(run.calls()) == 1, run.calls()
        run.ok('step', session, 'confirm', draft['now']['sha256'], drafting=False)
        status = json.loads(run.ok('status', '--json', session, drafting=False))
        assert status['handoff']['verified'] is True, status['handoff']
        print('seed command distilled passed: 1 stub call, goal lines kept by code, confirmed and verified')


if __name__ == '__main__':
    for agent in [False, True]:
        journey(agent)
    no_gray()
    commandless()
    relayed()
    readings()
    question_options()
    capped()
    refusals()
    launcher_form()
    distilled()
