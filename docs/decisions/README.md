# Decisions

Read this before you propose a large change or something that sounds obvious. Each record
holds one decision that spans several PRs or that agents would otherwise propose again.
Each record says when to revisit it.

## Records

| # | Decision |
| --- | --- |
| [0001](0001-agent-filed-issue-labels.md) | Agents file friction and cleanup issues with priority labels. |
| [0002](0002-operator-mac-first.md) | Tinkery runs on the operator's Mac. Cloud-only friction is out of scope. |
| [0003](0003-no-feature-flags.md) | No feature flags. Risky actions wait for an operator key. |
| [0004](0004-cron-agents-wait-for-budget.md) | No scheduled cleanup agents until a standing budget exists. |
| [0005](0005-mobile-first-web-app.md) | Tinkery becomes a mobile-first web app, and the terminal UI goes. |
| [0006](0006-garden-pages-move-and-turn.md) | (proposed) Garden pages can move and turn between thought and decision, but their words and stamp never change. |
| [0007](0007-agent-drafts-you-confirm.md) | An agent may draft a goal from any page; only your Confirm makes it a goal. |

## Decisions with another home

Do not copy these here. Read them where they live.

- The constitution and its dated amendments: [Yohaku](../yohaku.md).
- Shape owns the ledger, and Seed Me is retired: [Shape ledger](../design/shape-ledger.md).
- Zero default model budget, no real audio, no writes to operator storage:
  [AGENTS.md guardrails](../../AGENTS.md#guardrails).

## Adding a record

Copy the shape of an existing record: Status and date, Decision, Why, Revisit if. Keep it
to half a page. Take the next free number. Supersede a record with a new one and mark the
old one `superseded by NNNN`; never rewrite its history. If a record shapes a module, link it from that
module's row in [Modules today](../design/architecture.md#modules-today) in the same PR.
