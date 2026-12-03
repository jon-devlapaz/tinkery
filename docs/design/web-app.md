# Web app

Status: proposed by [decision 0005](../decisions/0005-mobile-first-web-app.md). Nothing here is shipped.
Read [the constitution](../yohaku.md) first.

## Shape of it

One controller sits behind every surface. Shape already works this way: the Shape screen and
`tinkery seed …` take the same steps ([command.rs](../../src/shape/command.rs)).
The web app adds a third surface over those commands. It adds no new rule.

1. **Commands first.** Each place gets named, one-step commands that save to its existing
   store. Think gets `tinkery think new|send|answer|skip|show|confirm` over the same
   `Conversation`, `BoardHost` and `seed_me` save that the screen uses. Garden filing gets
   `tinkery garden file|list`. Taste gets a verdict command.
2. **`tinkery web`.** The binary serves plain HTML, CSS and a small script, with no build step.
   It calls the commands above in process. A page read never saves, sends or calls a model.
   A write needs a press that names what it does. Confirming a goal still needs the typed
   word `confirm`.
3. **Pages in Socratink's style.** Paper and ink, one column up to 580px, one question at a
   time, Newsreader for questions and Inter for the operator's words. Tinkery's guesses get an
   ochre margin rule. Teal marks only the next action. The pages are designed for a phone first.
4. **Remove the terminal.** When a place has its page, delete its screen code. Remove ratatui
   and crossterm when the last screen goes.

Order: Think and garden filing, then Shape, Approve, Taste and Watch, then Tend's reading.

## Intake rules from Fable's review

- The words being filed stay in view while you choose a garden.
- You choose the garden once. Review names the destination.
- Each label names its author: "Your words", "Your answer · to …", or "Tinkery's reading · a guess".
  An internal id never shows.
- The reading lists what it did not carry, and what it deferred.
- Clarifying a saved thought upgrades its page. No twin page stays.
- Saving and its next step agree in words and in the control offered.

## Open for the operator

- How the phone reaches the Mac: the tailnet with `tailscale serve`, or home Wi-Fi with a pairing code.
