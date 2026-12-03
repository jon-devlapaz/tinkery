# Documentation

Start with the [README](../README.md) for shipped behavior. The
[Yohaku constitution](yohaku.md) governs decisions; this index only routes you
to the smallest relevant reference.

## Choose by task

| If you are working on… | Read |
| --- | --- |
| A first real task, from install to a running worker | [First task](first-task.md) |
| Terminal setup or a real drafting trial | [Terminal setup](terminal-setup.md) |
| Commands an agent or a script runs without a screen | [Headless commands](terminal-setup.md#headless-commands) |
| CLI, rendering, input, graph or presentation | [Principles](design/principles.md), plus the [Pinstar API](../vendor/pinstar/API.md) or [Graf API](../vendor/graf/API.md) when changing those libraries or adapters |
| Module boundaries or shared code | [Architecture](design/architecture.md) |
| Think interactions, records or model evaluation | [Think](design/think.md), [Think evaluation](design/think-evaluation.md) |
| Goal composition and rendering | [Goal block](design/goal-block.md) |
| Saving, history, Tend, Shape or continuation | The relevant section of [Tend and handoff](design/shape-and-handoff.md); [Shape ledger](design/shape-ledger.md) records its accepted design decisions |
| Shape reply refusals, measured offline | [Shape evaluation](design/shape-evaluation.md) |
| The mobile-first web app that replaces the terminal (proposed) | [Web app](design/web-app.md) |
| Approvals, external work, result review or measurement | [Approve](design/approve.md), [Watch](design/watch.md), [Taste](design/taste.md), [Menu and Measure](design/menu.md) |
| Local dictation | [Voice](design/voice.md) |
| Undoing a merged change or an install | [Rollback](rollback.md) |
| Decisions not to re-propose | [Decisions](decisions/README.md) |
| Tracing one goal's work for error analysis (`seed trace`, and later slices proposed) | [Tracing](design/tracing.md) |

Read only the relevant sections. For a change, the applicable contract and
current shipped behavior outrank proposals, snapshots and old issue status.

## Published work and proposals

Issues own proposal scope and status. Publication is not design acceptance,
implementation permission, data permission or budget.
