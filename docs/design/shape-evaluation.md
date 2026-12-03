# Shape evaluation

[`scripts/shape-eval.py`](../../scripts/shape-eval.py) replays recorded Shape replies through
today's binary and counts what its gates refuse. It makes no model call. A prompt or gate change
is then judged against the same replies before a paid dogfood round.

## Run it

```bash
cargo +stable build --locked
python3 -I scripts/shape-eval.py --binary target/debug/tinkery --output NEW_DIR ROUND_ROOT...
```

A round root is a dogfood TEST root (see the [dogfood kit](../terminal-setup.md#dogfood-kit)).
It holds `sessions/session-*/` with `ledger.json` and the kept Pi transcripts, and one checkout in
`home/dev/`. The script prints a summary and writes `NEW_DIR/report.json` with each reply's outcome.

## What it measures

- Each session is replayed from its goal with `tinkery seed new`, then `seed step` actions. A stub
  Pi prints the recorded replies in order. A question gets the answer the session recorded for the
  same question id.
- `refusals_by_rule` groups refusals by rule, with their quoted words and numbers removed.
- A replay that reaches a question nobody answered, or a draft with replies left, is `diverged`.
  An objection, revision or Think answer is not replayed.

Limits: replies recorded under an older prompt meet today's gates, so a gate added since then
counts against them. Compare two binaries on the same rounds, not one count against a target.
Once an earlier reply is refused, later replies can cite findings that were never saved. Read
`report.json` before you act on a count.
