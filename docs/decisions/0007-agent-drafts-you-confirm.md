# 0007: An agent may draft a goal from any page; only your Confirm makes it a goal

Status: accepted. Date: 2026-12-13. The operator decided on the phone: "Agent drafts, you confirm".

## Decision

Guess my goal may draw on any page in the garden, the operator's or an agent's. Every quote must still
be an exact span of a page in that garden, or the guess is dropped. A guess that leans on any page the
operator did not type says "Drawn from: pages you did not type" on its page and its card. Any agent may
also file a goal draft (`goal-<hex>.md`) in the same format. Only the operator's tap on Confirm goal
makes it a goal. Unchanged: an agent never writes words as if they were the operator's.
Before this, a guessed goal was kept only when every quote behind it was an exact span of typed words.

## Why

On 2026-12-10, 73 of the operator's 76 pages were "Kept earlier" (saved before typed versus pasted was
recorded), and only Orcas had typed words, so ten gardens could never reach a goal. Quotes no longer
prove the operator said it, so Confirm is the proof, and the card says where a guess came from. Guesses
stay visibly distinct from the operator's words ([Yohaku](../yohaku.md), article 1). Shipped in
tinkery-web PR 49.

## Revisit if

A confirmed goal turns out to rest on words the operator did not mean, or the operator asks that only
typed words may shape a goal again.
