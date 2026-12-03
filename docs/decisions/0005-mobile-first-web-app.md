# 0005: Tinkery becomes a mobile-first web app, and the terminal UI goes

Status: accepted. Date: 2026-12-03.

## Decision

The operator said on 2026-12-03: "I think I want to drop the terminal ui", then "Yes",
"Maybe making it themed after socraTink" and "Mobile first web app".

Tinkery's screens become a web app that is designed for a phone first. The Mac serves the app.
It follows Socratink's [conversation design](https://github.com/jon-devlapaz/socratink/blob/main/DESIGN.md):
paper and ink, one column, and one question at a time. Model help is marked in the margin.
The terminal UI (ratatui and crossterm screens, the menu and the key bars) is removed
after each place has a web replacement. Do not start new terminal-UI work.

These stay: the ledger as the only writer, verbatim originals, Think's reading engine,
Shape's gates, the `seed` commands and one controller behind every surface.

Fable's intake review applies to the web app as rules:
- The words being filed stay in view while you choose a garden.
- You choose the garden once.
- Each label names who wrote the text, never an internal id.
- The reading says what it did not carry.
- Clarify upgrades a saved thought and does not leave a twin page.

The plan and its order live in [Web app](../design/web-app.md).

## Why

The operator decides from a phone ([Yohaku article 2](../yohaku.md#2-action-stays-within-explicit-authority)
keys must work there). The terminal tied each verdict to the Mac. Fable's review found
16 intake frictions, and most of them were screen mechanics, not engine faults.

## Constraints

- The app serves only to the operator. A device must prove it is the operator's before any
  write. Reading a page never saves, sends or calls a model.
- Article 4 says "screen". This record reads it as any surface the operator sees. Only the
  operator can amend the wording.
- [0002](0002-operator-mac-first.md) still holds: the server runs on the operator's Mac.

## Revisit if

The operator wants a hosted service, more than one operator, or the terminal back.
