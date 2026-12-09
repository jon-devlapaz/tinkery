# Tinkery

## The big idea

Tinkery is a calm substrate where a messy thought becomes useful, checked agent work,
without losing your words or your control. Nothing runs without you: one next step, with a way out.

## The journey

**Think → Tend → Shape → Approve → work happens → Watch → Taste → Measure**

| Place | Purpose |
| --- | --- |
| **Think** | Clarify a goal or save a thought. |
| **Tend** | Your goals and thoughts. |
| **Shape** | Investigate and turn the goal into a confirmed Tink. |
| **Approve** | Understand the decision and exactly what you're authorizing. |
| **Watch** | See progress, blockers and decisions needing your attention. |
| **Taste** | See the result beside your original goal and say whether it is good. |
| **Measure** | Judge accepted, checked results against your effort. |

This is the product flow, not all shipped behavior. Originals remain verbatim;
confirmed goals stay unchanged through handoffs. Readings and suggestions are guesses.

## What Tinkery builds on

- **SDLC** organizes external implementation, checks and review.
- **GitHub** holds issues, PRs, checks and reviews.
- **You** authorize work and judge results.

Tinkery connects those records; it doesn't invent a competing set of approvals.

Goal confirmation, brief confirmation and implementation approval are separate.
Copying a prompt authorizes none of them and starts no agent. Voice is local dictation.

## What works today

- **Think:** clarify a dump and explicitly save the confirmed goal, unchanged, to
  `~/.local/share/tinkery/sessions/` with a record in `~/.local/share/tinkery/think/`.
  Questions offer a suggested answer when available: F1 can copy it for editing; Enter sends.
  F1’s “Add a dump to this conversation” keeps the reading and adds words to the same conversation.
  After a send, F1’s “Save my words as a thought” saves the original shown on the left.
  Ctrl-PgUp/PgDn switches originals. Saving changes no reading or goal and calls no model.
  When started in Git, the menu names the repository and the record keeps its origin.
  Outside Git, the menu offers `g` to run `git init` in the launch folder. It commits nothing.
  In a Git project, Enter saves fresh words at once in the garden you saved in last. The first save names a garden.
  Then F1 can move the save, make it a decision, or clarify it into a goal.
  A saved thought keeps your exact words. A confirmed goal also keeps its private session and Think record.
- **Gardens as JSON:** `tinkery garden list DIR`, `garden read DIR GARDEN` and `garden save DIR GARDEN`
  serve the project's gardens to another surface, such as the web app. `save` files the exact
  words from standard input as a thought. A repeated save keeps the first page. Reads write nothing.
  `garden move DIR FROM PAGE TO` moves a thought or decision to another existing garden, and
  `garden retype DIR GARDEN PAGE decision|thought` turns it. Words and first-saved time never change.
  `garden add DIR GARDEN PAGE` keeps the words from standard input as an addendum beside a thought
  or decision. The page never changes, and its addenda move and turn with it.
  `garden forget DIR GARDEN PAGE` moves a thought or decision into the garden's `forgotten` folder,
  and `garden restore` brings it back. `garden forget-garden DIR GARDEN` moves a whole garden into
  `tink-wiki/forgotten`. Nothing is deleted.
  In a project whose Git config sets `tinkery.autocommit` to true, each of these commands, and
  `fetch`, `research` and `summarize`, then commits what changed under
  `tink-wiki`, and nothing else, and starts `git push` without waiting for it. It pushes only when
  every unpushed commit touches `tink-wiki` alone, and never asks for a password.
  A failed commit keeps the change on disk and says why in `commit_failed`.
- **Sources, X and YouTube:** `tinkery garden fetch DIR GARDEN PAGE` fetches the text behind the first
  X or YouTube link in a thought: captions through `yt-dlp`, or one post through X's official oEmbed.
  The text is kept beside the thought, marked as not your words, and moves with it. The thought never
  changes. Only the link leaves the Mac, and no model is called. `garden fetchers` says which fetchers answer.
- **Research a thought:** `tinkery garden research DIR GARDEN PAGE` sends one thought and your fixed
  research prompt to Claude Code's Opus. It gets web search, web fetch and Monid's free endpoints
  only: no files, shell or settings. The answer names every model the run used, each tool it
  asked for with how often, and any tool call it refused. The answer is kept beside the thought, marked as not your words, and moves with
  it. A run stops after ten minutes and keeps the reason when it fails. Each run spends model calls.
- **Related by meaning:** `tinkery garden related DIR GARDEN` sends a garden's pages, their addenda and
  fetched titles only to an embedding model on this Mac (Ollama's `nomic-embed-text` at
  `127.0.0.1:11434`) and answers which pages are close in meaning, and in which groups. A link means
  two pages are about the same specific thing: each is among the other's two closest, and their
  similarity clears a bar: the average similarity of the garden's pairs plus one standard
  deviation, held between 0.80 and 0.85. Any other
  address refuses before anything is sent. It writes nothing, and no cloud model is called.
- **Summarize a thought:** `tinkery garden summarize DIR GARDEN PAGE` sends one thought and the text
  fetched from its link to Claude Code's Sonnet with no tools, no MCP server and no settings. The
  summary is kept beside the thought, marked as not your words, and moves with it. A run stops after
  three minutes. Each run spends model calls.
- **Think on a thought, without a screen:** `tinkery --operator human think step DIR GARDEN PAGE ACTION`
  runs one action on one kept thought and prints where Think is as JSON. `read` sends the thought's
  exact words, `answer QUESTION` sends the answer on standard input, and each makes one reading with
  the saved model. `look`, `skip QUESTION` and `shown REVISION` call no model. An answer or skip names
  the question it is for. The thought's question and guess wait in `think-waiting` beside the Think
  records until `discard`, which works even when they no longer replay. `confirm REVIEW_SHA256` with
  `confirm` on standard input saves the whole review the page showed, in the thought's own garden,
  and adds no thought.
  `tinkery think models` lists the saved model and the models Pi and Claude Code offer, calling
  no model. A step can name its own with `--shape-pi --harness H --model M`; that writes nothing to
  the saved setup. Each reading keeps the model that made it, and confirming needs no model.
  `--shape-distilled` makes Shape draft with the distilled step, with the saved model or `--shape-pi`: a short prompt,
  with Tinkery writing every word it already holds. Its gates and confirmation are unchanged.
- **Ask this garden:** `tinkery --operator human think ask DIR GARDEN` sends that garden's thoughts,
  your exact words, in one model request with the saved model. It prints either no goal, or one goal
  guess with the exact thoughts that point to it. Tinkery refuses any quote that is not an exact span
  of a thought in that garden, and shows nothing of a refused reply. It writes nothing.
  `think mark DIR GARDEN still|not` keeps your mark on a shown goal, read from standard input, as
  one line in the Think records' `asks.jsonl`. It calls no model and keeps nothing unless the
  goal's quotes are still exact.
  `think aim DIR GARDEN` aims higher on a shown goal you still want: one model request, answered
  with up to three higher aims, each with a "shows it worked" check. A rung without a check is
  dropped. The goal and its quotes never change; `think mark … aim` keeps the one you pick.
  Marks are `still`, `not`, `wrong` ("Not what I meant") or `aim`. `think last DIR GARDEN` reads
  back the last kept answer and its pick with no model call, while its quotes are still exact.
- **Tend:** open Tend, pick a goal garden, then open a saved thought, decision or goal.
  Each page states when it was first saved, and a garden lists pages oldest first.
  Each project has one [tink-wiki](docs/design/shape-and-handoff.md#project-wiki-and-goal-gardens).
  Linked Git worktrees share the wiki in the main checkout.
  Without a wiki, Tend offers `w` to make it; the first save also makes it.
  Choose **Earlier project view** to open the repository graph, link goals, or find older saves.
  In that view, arrows select a node and Enter opens it.
  In this repository, press `f` to review an
  automatic connection between goals. An explicit `F2` uses one drafting request.
  Review the sources, press `p` to edit the proposed goal, then `F2` to save and open Shape.
  In connection review, `f` saves or replaces one correction for later requests. `x` clears it.
  These actions make no model calls. The next explicit request includes the exact guidance.
  Press `r` in detail for [Think history](docs/design/shape-and-handoff.md#think-history)
  when its saved record verifies.
- **Shape:** press `s` in goal detail or choose menu place 3 to see the current question,
  draft Tink or verified Tink. With real drafting set up
  ([terminal setup](docs/terminal-setup.md#launch)), the saved allowance or `--shape-budget RESPONSES` (default zero)
  sets the launch allowance, in model responses, shared by Think, Tend connections and Shape. Enter saves an answer and lets an agent investigate the next with
  read-only tools, and confirms the Tink when you type `confirm` after reading it to the end; F1 Revise the draft
  sends a correction back for a new draft.
  Agents operate Think and Shape with `--operator agent`; their saves are
  [recorded as the agent's](docs/design/think.md#confirmation-attribution-185). `F1` lists
  every other action allowed now by number: So far (the whole goal and decisions), objecting
  to an assumed default, optional one-call teach-back on a draft (mismatches never block
  confirming), the options on a hard-to-undo question after your instinct, and ending a
  session, which asks once more. Tinkery owns the ledger, Tink Contract checks,
  confirmation, verification and ending; no viewer or network read is involved.
  Without a screen, `tinkery seed` commands read intake JSON, save a goal's exact words, take one explicit step or start a confirmed Tink's worker as F2 does.
  [Headless commands](docs/terminal-setup.md#headless-commands) lists them, with runnable examples.
  With `--operator agent`, `answer --relayed FILE` records the operator's relayed words as their own answer, origin unverified.
  `tinkery seed show DIR` lists what was decided without you (answers not recorded as yours, and assumed defaults) and `gray`, the questions it asked that you have not answered;
  see [Shape without a screen](docs/design/shape-and-handoff.md#without-a-screen).
  `tinkery seed trace DIR` prints that goal's records from Think to Taste as JSON lines, for error analysis: your words verbatim, transcripts only by path and SHA-256, and each missing record as `unknown`. Pi's Think and Shape session files stay local for 90 days so the trace can link them.
  See [Tracing](docs/design/tracing.md).
  `tinkery --sdlc-root ROOT seed wait DIR` blocks, read-only, until the driving agent is needed, then prints the event and the next allowed action as JSON.
  Its draft guidance and artifact reference are bundled; no external skill is needed.
  The agent's step reads the repository where the goal was made, else the one named by
  `--sdlc-root`, else where Tinkery started. A ready Tink points to Approve.
- **Approve:** menu place 4 shows verified Tinks, oldest first, with their exact goal
  and acceptance checks. `c` copies run creation and intake commands; nothing runs.
  `b` reviews an explicit bounded Pi start; after the full disclosure, F2 creates and
  imports the run, prepares its isolated build checkout and launches the worker.
  Supply `--worker-model provider/model:thinking --worker-responses N`; the default
  worker allowance is zero, separate from drafting.
  With `--operator agent`, F2, `l`, `u` and `n` share one relayed-authorization door:
  supply `--worker-authorization FILE` containing the operator's verbatim words bound exactly
  to the Tink Contract hash, step, model pin and response cap. Missing or mismatched authorization refuses
  before work. The review shows the words and authority `operator, relayed`; provenance
  cannot be verified. Each admission appends to `runs/<slug>/worker-authorization.jsonl`.
  An agent can add `--driver-session ID`, its own session ID; each admission records it there.
  Human and undeclared F2, `l` and `u` keep their existing direct consent without a relay file.
  Choose **Build and verify** to have SDLC check the commit the worker submits. Taste shows
  that commit for your judgment. [Start options](docs/design/approve.md).
  Goal confirmation, Tink confirmation and worker start remain separate yeses, unless the
  operator gave a standing grant for two-way, small work (Yohaku Art. 2). A standing grant file
  starts only a Tink with no `gray` item; the review shows authority `operator, standing grant, relayed`.
  See the [relay file contract](docs/design/approve.md#start-a-worker). Navigation never starts work.
  Recent Pi launch logs show how many
  responses workers used before editing. The review warns when your cap leaves too little
  room for an edit and a follow-up. The worker screen retains
  requests across navigation and offers explicit refresh, resume, finish, stop and
  verification. When the current step can do nothing more (a start refused after the run
  was created, an uncertain launch, a completed or stopped step), `n` starts a new step
  (`build-2`, …) under this launch's worker allowance as a new cap; an agent needs relayed
  words for that cap. Home `b` reopens it; Watch `b` selects an existing run.
  Intake rechecks the Tink Contract through this executable with `--tinkery PATH`.
  A Tink known to come from another repository stays readable but cannot be copied
  into the named checkout; unknown origins keep copy with a note.
  Tinks already started move to Watch. See [Approve](docs/design/approve.md).
- **Watch:** reads the project's runs when opened or on `r`, with runs waiting on you first.
  Approve and Watch use the project you opened Tinkery from if tink-sdlc is installed
  there. Use `--sdlc-root PATH` to choose another project. Matched runs show their
  exact saved goal; changed or missing originals stay unknown. It runs only read-only
  status commands and changes no records. An optional `--codex-report RUN_UUID:CHAT_ID:PATH`
  adds one saved Codex observation and suggested next step, with its original time and age.
  It is not a live connection. See [Watch](docs/design/watch.md#codex-observation).
- **Taste:** menu place 6 uses `--sdlc-root PATH`. `r` explicitly reads runs and their
  recorded PRs or current checked local commits; handoff prose supplies no links.
  `v` runs the disclosed `tinkery.preview` command from an exact-commit temporary checkout
  and opens its local URL when it answers. Esc stops it. Local results need no GitHub PR.
  The list pairs each available result title with a goal excerpt. Open a result to see
  what was built, your goal and the first human check reported pending.
  With no such check, it asks “Is this good?” Only a human can press `w` to write a verdict.
  F2 saves pass or fail with their words and the checkout's git name. Saving requires
  tink-sdlc 1.53.0 or later to check that the reviewed run is still the one being labelled.
  After a failed local result, `s` opens Shape with the confirmed goal, rejection words,
  checked commit and prior decisions. F2 saves the new attempt in a separate checkout.
  `e` shows checks, owed gates, the whole goal, IDs and evidence. For PR results,
  `o` opens the PR and `a`/`c` copy external review handoffs. Once a person accepts
  the result elsewhere, `l` reports that decision for this view and
  reveals one italic next-dump guess; `t` opens it for editing in Think. Enter opens the fresh-input choice before sending.
  No unmet conditions means observe the accepted behavior, not invent another feature.
  See [Taste](docs/design/taste.md).
- **Measure:** `r` explicitly reads this repo's PRs updated in the last 30 days from
  GitHub through `gh`. Lists all states; Enter shows dates, author, URL and reported
  PR-head checks. No metrics or acceptance claims. `p` reads this checkout's closed runs
  as postmortems: gates you decided, corrections, Pi responses and whether the merge held,
  with `?` for unknown. See [Run postmortem](docs/design/menu.md#run-postmortem).
- **Light or dark:** Ctrl-T or the `dark` label beside `?` switches every screen to warm
  charcoal until you quit; each launch starts light. See [principles](docs/design/principles.md#visual-meaning).

On first default-root launch, old saved sessions move once to Tinkery's sessions folder,
with a visible notice and no Think-record writes. History matches unique ledger session IDs. Leftover old and new roots
refuse rather than merge; no old-root reader remains. Runs bound to moved Tink Contracts show unknown
in Watch, not a guessed match.

## What success means

**Useful, verified changes per hour of your attention**, not more agents or code.
Active effort is not elapsed time; passing checks is not your acceptance. Unknown
evidence stays unknown. Improvement needs a separately permitted baseline and trial;
it is not a measured claim.

## Try it

Fresh Debian or Ubuntu clone:

```bash
./scripts/cloud-setup.sh
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PWD/.cloud-tools/node/bin:$PATH"
cargo +stable run --locked -- --home
```

Think is practice: no model calls or saved goals. In fresh Think, Enter saves a thought in a Git project and opens the goal-or-thought choice elsewhere.
After the first send, Enter sends directly. Shift+Enter adds a line when supported, otherwise use Ctrl+J
(see [Keys](docs/terminal-setup.md#keys)). F1 lists more actions. Esc returns to the menu.
Tend writes needs only when you explicitly link or unlink.
Add `--snapshot` for text output.

Real drafting needs a model and an explicitly authorized allowance of model responses; provider
charges may apply. Press `m` on the menu, or click the `practice` label, to choose the
harness (Pi or Claude Code), model, thinking level and responses each launch: `s` saves them in
`~/.config/tinkery/model.json` and later launches draft with them. `--shape-pi --model
provider/model-id` and `--shape-budget RESPONSES` override them for one launch and save
nothing. Out of responses, F1's Model and responses row adds more for this launch only.
`--help` lists options. See [the Model panel](docs/design/menu.md#model-setup).
[Terminal setup](docs/terminal-setup.md#launch) gives an isolated trial.
[First task](docs/first-task.md) is the one path from install to a running build worker, with a
readiness check that makes no model calls.

## Read next

- [Documentation index](docs/README.md): find the governing rules, task contracts,
  setup, proposals and recorded evidence.
- [Constitution](docs/yohaku.md): governing principles.
- [Working guide](AGENTS.md): macOS setup, verification and contribution rules.

GPL-3.0-only; see [LICENSE](LICENSE).
