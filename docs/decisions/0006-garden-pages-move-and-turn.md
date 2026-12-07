# 0006: Garden pages can move and turn, but never change

Status: proposed. Date: 2026-12-03.

## Decision

A thought or decision page can move to another existing garden, and can turn between thought and
decision. Neither changes the page's words or its first-saved stamp. A move links the same file
into the new garden before it leaves the old one. A turn changes only the heading. Goals never
move or turn. A target that keeps the same words from another save refuses, and both pages stay.
Before this, garden pages were only added.

## Why

The operator chose step 2 option A, quoted: "A". It includes moving a thought to another garden
and marking one as a decision, from the phone. Append-only storage could not do either.
Keeping the words and stamp byte for byte keeps the operator's originals verbatim
([Yohaku](../yohaku.md)).

## Revisit if

A page needs a history of where it lived, or a goal needs to move.
