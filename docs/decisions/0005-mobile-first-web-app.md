# 0005: Tinkery becomes a mobile-first web app, and the terminal UI goes

Status: accepted. Date: 2026-12-03. Accepted 2026-12-07: the operator answered "yes" to
"merge decision 0005, which makes the web app the face and drops the terminal UI. Then hold new
features for one week of real phone use."

From acceptance, agents add no new terminal-UI work. Terminal-only issues are kept, not fixed.

## Decision

On 2026-12-03 the operator wrote, in order:

1. "I think I want to drop the terminal ui".
2. "Yes". It answered a recommendation that the operator's words reach the garden through any
   agent or chat, with Tinkery as the engine. The same message asked the operator to confirm the drop.
3. "Maybe making it themed after socraTink". It answered whether Think's model reading goes too.
4. "Mobile first web app".

Proposed reading of those words: Tinkery's screens become a web app that is designed for a phone
first, and the Mac serves it. The terminal UI goes after each place has a web replacement.
The Socratink theme and the removal order are proposals until the operator accepts this record.
The plan lives in [Web app](../design/web-app.md).

These stay: the ledger as the only writer, verbatim originals, Think's reading engine,
Shape's gates, the `seed` commands and one controller behind every surface.
[0002](0002-operator-mac-first.md) and [0003](0003-no-feature-flags.md) still hold.

## Why

The operator's fourth message asks for a mobile-first web app. The terminal ties each verdict to the Mac.

## For the operator

- [Article 4](../yohaku.md#4-make-room-for-informed-judgment) says "screen". This record reads it as
  any surface the operator sees. Only the operator can amend the wording.
- [Article 2](../yohaku.md#2-action-stays-within-explicit-authority) keeps work private by
  default. The app therefore must prove the device is the operator's before it serves any page.

## Revisit if

The operator wants a hosted service, more than one operator, or the terminal back.
