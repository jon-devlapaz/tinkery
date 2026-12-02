---
name: control-tinkery
description: Run your Tinkery change and prove it works before you open or merge a PR. Use for the "Verified by" proof of medium and high risk changes.
---

# Control Tinkery

These commands make no model calls. Never run the binary against the operator's HOME,
sessions, installs or Pi ([AGENTS.md guardrails](../../../AGENTS.md#guardrails)). Before the Build and
See a screen rows, create a TEST root with `python3 scripts/dogfood-kit.py new` and source its
`env.sh`. The other rows give themselves a temporary HOME.

| Job | Command |
| --- | --- |
| Doctor: is the setup ready | `python3 scripts/first-task-check.py --operator agent --tinkery target/debug/tinkery` |
| Build | `cargo +stable build --locked` |
| See a screen | `cargo +stable run --locked -- --operator agent --snapshot --no-color` |
| Drive one journey | `python3 tests/<journey>_terminal.py` (each file allocates its own TEST HOME) |
| Full gate | `python3 scripts/full-check.py` (the same block CI runs) |
| Agent dogfood root | `python3 scripts/dogfood-kit.py new`, then follow [dogfood kit](../../../docs/terminal-setup.md#dogfood-kit) |

## Prove a change

1. Build, then show the screen your change affects with `--snapshot`. Paste the lines that
   changed under "Verified by", before and after.
2. Run the PTY journey that covers the change. If none covers it, add one to `tests/` that
   asserts what the operator sees, and prove it fails when the change is reverted.
3. Run `python3 scripts/full-check.py` before you ask for review.
4. Report stub results apart from operator dogfood: stubs prove mechanics, not goal quality.

## Health after an install

Only the operator asks for an install. `python3 scripts/install.py` prints the commit and
SHA-256 it installed. Compare that commit with `git rev-parse origin/main` after a fetch.
The installed binary cannot report its own commit yet.
