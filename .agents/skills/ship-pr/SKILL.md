---
name: ship-pr
description: Take an open Tinkery PR to merged or parked. Use when a PR is ready for review, or to review another agent's PR.
---

# Ship PR

`npx kcd-skills@1.7.0 autopilot ship-pr` decides the next step from the PR state and
[.github/ship-pr.json](../../../.github/ship-pr.json). Do the one step it returns, then run it again.
It is the one external tool agents run. Keep it pinned, and raise the pin only in its own PR.

## Risk

Name the risk under "System recap" in the PR.

- **high**: changes [Yohaku](../../../docs/yohaku.md), what starts an agent or harness, what spends
  model budget, what leaves the operator's machine, installs on the Mac, or a one-way door.
  The loop parks it, and the operator merges.
- **medium**: changes what the operator sees or does, or a module's contract. Needs
  [control-tinkery](../control-tinkery/SKILL.md) proof.
- **low**: everything else: docs, tests, refactors behind an unchanged interface.

When unsure, pick the higher tier.

## Loop

1. Fill in the [PR template](../../../.github/pull_request_template.md).
2. Run `npx kcd-skills@1.7.0 autopilot ship-pr <number> --risk <tier> --json`. Where `gh api graphql`
   is blocked, gather the state with `gh api` REST and pass `--input state.json` (`--schema` prints the format).
3. Do the step it returns: fix CI, answer review, resolve conflicts, update the branch, or wait.
   Pass `--merge` only when it says `ready-to-merge` for a tier in `autoMergeFor`.
   Where GraphQL is blocked, do the returned step through REST: merge with
   `gh api -X PUT repos/jon-devlapaz/tinkery/pulls/<number>/merge -f merge_method=squash -f sha=<head-sha>`,
   update with `gh api -X PUT repos/jon-devlapaz/tinkery/pulls/<number>/update-branch`.
4. Repeat until it says `done` or `parked`. Tell the operator what a `parked` PR needs.
5. After merge, file leftover friction and `Cleanup:` work as issues
   ([decision 0001](../../../docs/decisions/0001-agent-filed-issue-labels.md)): search first,
   one priority label, `needs-decision` when only the operator can decide.

## Review another agent's PR

The reviewer did not write the change. Never set `agent-review` on a PR you wrote.
Work from the diff in a separate checkout and change no code.

1. Run [merge-risk](../merge-risk/SKILL.md) against the PR and the Tink or request it serves.
   Alignment is poor, and blocks, when "Why" does not quote the operator's request or Tink
   exactly, or when the diff does more than that quote asks or leaves undone a part the PR claims.
   A PR can do a named part of the quote when "Why" says where each other part went.
2. Post its output as one PR comment.
3. Set the `agent-review` status on the PR head, with `target_url` set to that comment:
   `success` when merge risk matches the PR's tier and nothing blocks, else `failure` with the reason.

```bash
gh api repos/jon-devlapaz/tinkery/statuses/<head-sha> -f state=success \
  -f context=agent-review -f description="Merge risk: low" -f target_url=<comment-url>
```

A new push makes the status stale, so review the new head again.
