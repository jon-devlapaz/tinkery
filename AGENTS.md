# Working on Tinkery

**Read [docs/yohaku.md](docs/yohaku.md) first:** the constitution wins over guides,
designs and briefs. Only the operator amends it; report discrepancies, never edit it.
[README.md](README.md) describes shipped behavior.

## Guardrails

- Subtract first; say each thing once, plainly.
- Fewer, deeper modules, smaller interfaces. Check data once where it comes in, keep
  that guarantee in types, then just use it. Write one-off logic right where it's used
  instead of splitting it into a function ahead of time. Skip try/catch wherever you can.
- Check changeability: name the [architecture diagnostics](docs/design/architecture.md#design-score)
  moved. Module and `pub` comments state promises and refusals, not implementation;
  the build requires them.
- Preserve operator originals verbatim; readings are guesses.
  Keep the displayed, confirmed goal unchanged through saving and handoff.
- Navigation and copying never launch agents. Goal confirmation is neither seed
  confirmation nor implementation permission.
- Work from a confirmed Tink, or the operator's own request, on a branch and open a PR. Merge it
  yourself once CI is green, there are no conflicts and a reviewer who did not write the change
  has checked it against the Tink or the request. Follow [ship-pr](.agents/skills/ship-pr/SKILL.md):
  the reviewer posts its verdict on the PR, and high-risk PRs wait for the operator. The one exception is the
  [tink-sdlc bump](.github/workflows/tink-sdlc-bump.yml): it merges itself when CI passes and it
  is exactly tink-sdlc's own upgrade.
  If the operator asks for drafts only, create and merge nothing until they say so.
- Model and provider calls require an explicit budget. The default is zero.
  Eval commands are outside zero-call verification.
- Agent operators (Pi via herdr) always launch Tinkery with `--operator agent`.
- Never record real audio; voice tests use fake engines and recorders, never native addons.
- Use temporary TEST roots. Never write to `~/.local/share/seed-me` or
  `~/.local/share/tinkery`, or change operator sessions, installs, launcher, Pi,
  Pi Voice or the operator's Seed Me checkout. The one exception: if the operator asks you
  to install or update Tinkery, run `python3 scripts/install.py` from an up-to-date `main`
  checkout. Never copy the binary or write the launcher yourself.
- Fix a bug from its observed cause. After two failed fixes, add logging and collect
  observations; after three, stop and hand over a fresh brief: problem, goal, failed attempts.
- Read relevant tests and design before implementation; update changed decisions.
  Read [decisions](docs/decisions/README.md) before you propose a large change.
  Prove medium and high risk changes with [control-tinkery](.agents/skills/control-tinkery/SKILL.md).
  Add regressions, prove important protections fail when reverted, then restore them.
  Tests assert what users observe through public interfaces; never add test-only access
  to private state. Drive Think through its input, not `Conversation`'s capped test accessors.
  Unowned ideas confer neither shipped behavior nor build permission.
- For agent-facing docs, use `writing-for-agents`: one rule per authoritative home,
  task detail behind pointers.
  Preserve safeguards and runnable commands; brevity is not permission to weaken them.
  `tests/test_documentation.py` checks links, headings, paths, options and reachability.
- Create each task's worktree at `~/dev/worktrees/<repo>/<branch>`, never inside a checkout
  or beside one.
- At rest, keep a clean `main` matching `origin/main` after a fetch, with no stashes,
  extra worktrees or leftover branches. Report open PRs instead of cleaning them up. Delete only
  merged branches (`git branch -d`); never force-delete branches, drop stashes or
  remove worktrees for cleanliness.

## Response style

Each reply spends the operator's attention, so it must earn its place ([Yohaku](docs/yohaku.md)).
Write in plain technical English, modelled on
[simple-english](https://github.com/arekhalpern/simple-english) (ASD-STE100):

- Lead with what the operator must decide or do, then the result (BLUF). Ask at most one question.
- Use SBAR (situation, background, assessment, recommendation) for handovers and status updates.
- Cut each line that does not change what the operator does next.
- Name the state of each claim: proposed, attempted, observed, checked or accepted.
  Say unknowns and failures plainly, with the next step.
- Quote the operator's words exactly, and mark your readings as guesses.
- Give one fact per sentence: at most 20 words for an instruction, 25 for a description.
  Use active voice and simple tenses.
- Write "must" for a requirement and "can" for a possibility, never "should", "may" or "might".
  Put a condition before its instruction: "If CI fails, read the log."
- Keep one name for one thing. Write complete sentences with articles. No semicolons,
  arrow chains or filler that states no fact.
- Never change code, commands, identifiers or quoted errors.

## Layout and design entry points

Read only the relevant task contract from the
[documentation index](docs/README.md). The [architecture map](docs/design/architecture.md#modules-today)
shows module responsibilities.

## Cold setup

Fresh Debian or Ubuntu clone with Bash and Git:

```bash
./scripts/cloud-setup.sh
```

The script installs missing prerequisites, stable Rust with rustfmt and Clippy, and Node.
It prints the verification exports and can be rerun safely. It downloads only
prerequisite packages, not providers, microphones, native voice engines or speech models.
Apt may need root or sudo.
Opt in to the fast pre-push checks once per checkout: `git config core.hooksPath .githooks`.

CI uses stable Rust: Ubuntu on pull requests, Ubuntu and macOS on `main` (fmt and Clippy run on Ubuntu only); use that updated stable for Clippy.
Never alter operator toolchains without approval. On macOS, provision Rust, Python 3
and Node separately (bootstrap refuses macOS). No external skill checkout or other
developer's files are needed.

## Full zero-call verification

[The Rust test wrapper](scripts/rust-tests.py) runs the workspace in a fresh TEST HOME
and refuses default application storage.

When the change is finished, run `python3 scripts/full-check.py` once from the repository root.
While working, run only the tests that cover your change. The full check's shared
launch guard gives the exact block below a temporary TEST HOME; do not run binary
verification against the operator's HOME. Cold-clone CI runs the block when setup may change. [CI routing](scripts/ci-scope.py) and its
[regressions](tests/test_ci_scope.py) define prose-only exceptions and fail-closed gates;
code changes require the full block. [The Python runner](scripts/python-tests.py) runs files
in parallel; with `TINKERY_TEST_TIER=pr`, as on pull requests, it skips only the slow journeys it
lists, which still run on every push to `main`.

Node is only for `voice/*.test.mjs` and `pi/*.test.mjs`. Keep the invalid `TINKERY_NODE` for voice PTYs;
Python journeys use the real binary, stub providers and temporary roots.

<!-- full-check:start -->
```bash
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PWD/.cloud-tools/node/bin:$PATH"
export TINKERY_NODE=/tinkery-TEST-no-node
rustc +stable --version
node --version
python3 --version
cargo +stable build --locked
cargo +stable run --locked -- --operator agent --home --snapshot
cargo +stable run --locked -- --operator agent --snapshot --no-color
python3 scripts/rust-tests.py
node --test voice/*.test.mjs pi/*.test.mjs
python3 scripts/python-tests.py
cargo +stable fmt --all -- --check
cargo +stable clippy --workspace --all-targets --locked -- -D warnings
```
<!-- full-check:end -->

[Try it](README.md#try-it) without the installed launcher. `--snapshot` prints
100×30 without terminal mode or provider calls; `NO_COLOR=1` or `--no-color` retain non-color
cues. [Terminal setup](docs/terminal-setup.md#launch) has isolated real-drafting instructions.

## Work intake

All work goes through Tinkery: Think the goal, Shape a Tink, Approve the start, Taste the result.
An issue is optional. File an issue only for work that serves Tinkery,
after searching for an open duplicate, with the [task template](.github/ISSUE_TEMPLATE/task.yml).
Show the draft, and publish it only on the operator's word. The one exception: file friction and
`Cleanup:` issues yourself, with the [friction form](.github/ISSUE_TEMPLATE/friction.yml), one
priority label and `needs-decision` when only the operator can decide
([decision 0001](docs/decisions/0001-agent-filed-issue-labels.md) names the only labels).
With permission to work friction, take the highest priority first. `needs-decision` issues
wait for the operator.

Permission is the operator's confirmed Tink, their typed words or their standing grant, never an
agent's claim or a published issue. A material scope change needs a new confirmation. Design
acceptance, implementation, data use and budget are separate decisions. Parallel work needs
confirmed, non-blocking Tinks that write different modules.

Use one branch and PR per Tink; stay within its scope and fill in the
[PR template](.github/pull_request_template.md). Close an issue with
completion evidence or an explicit reason. Report Rust, Node and Python counts, PTY
journeys and sizes, failures and reversion probes separately from operator dogfood:
stubs prove mechanics, not real-dump goal quality.


<!-- AI-Native SDLC Router -->
## SDLC Workspace
- Read `_system/SDLC.md` for setup, evidence boundaries, and recovery.
- Inspect `python3 _system/scripts/sdlc.py status` before creating a run.
- Read `stages/<stage-name>/CONTEXT.md` before processing a stage.
- Keep factory references in `_shared/` unchanged during feature runs.
- Use separate worktrees or clones for code-writing runs.
- Stage skills: see the Skills section of the current stage's CONTEXT.md.
- Need a specialised skill mid-task? `tink-route --receipt runs/<slug>/skills.jsonl "<what you need>"` prints it on stdout; exit 1 means none fits, so continue without one.
<!-- End AI-Native SDLC Router -->
