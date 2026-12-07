# Web app

Status: the direction is accepted in [decision 0005](../decisions/0005-mobile-first-web-app.md).
The plan below is a proposal; [tinkery-web](https://github.com/jon-devlapaz/tinkery-web) holds what
ships. Read [the constitution](../yohaku.md) first.

## Shape of it

One controller sits behind every surface. Shape already works this way: the Shape screen and
`tinkery seed …` take the same steps ([command.rs](../../src/shape/command.rs)).
The web app is one more surface over the same controllers. It changes no ledger, gate or
confirmation rule.

1. **Commands first.** Each place gets named, one-step actions over its existing store and
   controller. Think's actions drive the same visit the screen drives. Garden filing and Taste's
   verdict get actions too.
2. **`tinkery web`.** The binary serves plain HTML, CSS and a small script, with no build step.
   It serves nothing until the device proves it is the operator's. A page read never saves,
   sends or calls a model. A write needs a press that names what it does. Confirming a goal
   still needs the typed word `confirm`.
3. **Pages.** Designed for a phone first: one column, one question at a time, the operator's
   words with the most room. The proposed theme follows Socratink's
   [conversation design](https://github.com/jon-devlapaz/socratink/blob/main/DESIGN.md)
   (paper and ink, Newsreader and Inter) inside [Yohaku's colour jobs](../yohaku.md#colour-has-one-job-each):
   guesses are italic, the question and the current place are jade, consequence is rust, and a saved
   thought is violet.
4. **Remove the terminal.** When a place has its page, delete its screen code. Remove ratatui
   and crossterm when the last screen goes.

Proposed order: Think and garden filing, then Shape, Approve, Taste and Watch, then Tend's reading.

## Proposed intake requirements

Fable's intake review on 2026-12-03 logged frictions in the terminal intake
([#1193](https://github.com/jon-devlapaz/tinkery/issues/1193)). Proposed for the web pages:

- The words being filed stay in view while you choose a garden.
- You choose the garden once. Review names the destination.
- Each label names its author: "Your words", "Your answer · to …", or "Tinkery's reading · a guess".
  An internal id never shows.
- The reading lists what it did not carry, and what it deferred.
- Clarifying a saved thought upgrades its page. No twin page stays.
- Saving and its next step agree in words and in the control offered.

## Open for the operator

- How the phone reaches the Mac: the tailnet with `tailscale serve`, or home Wi-Fi with a pairing code.
