# Rollback

Tinkery has no server. A deploy is [`scripts/install.py`](../scripts/install.py) on the operator's
Mac, and only the operator asks for one ([AGENTS.md guardrails](../AGENTS.md#guardrails)).
Every PR names its own rollback under "Roll back by" in the
[PR template](../.github/pull_request_template.md).

## Undo a merged change

Revert the merge commit on a branch and open a PR. It ships like any other change:

```bash
git revert -m 1 <merge-sha>
```

## Undo an install

`install.py` keeps the build it replaced as `~/.local/share/tinkery/bin/tinkery.previous`.
The fastest undo is to install from an older `main` commit. Only the operator runs this. An agent
installs only from an up-to-date `main`, so an agent stops here and asks the operator:

```bash
git checkout <good-sha>
python3 scripts/install.py
git checkout main
```

Never copy `tinkery.previous` over the binary by hand and never edit the launcher;
`install.py` is the one install path.

## Data written by a newer build

Older binaries can refuse records a newer build wrote. Keep those records; do not delete them
to make an older build start. Install a build that reads them, as
[Correction formats and recovery](design/shape-and-handoff.md#correction-formats-and-recovery) describes.
