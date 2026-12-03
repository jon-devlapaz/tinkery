# 0001: Agents file friction and cleanup issues with priority labels

Status: accepted. Date: 2026-12-02.

## Decision

Agents file `friction` and `Cleanup:` issues without asking first. Each one gets exactly
one priority label (`P0` to `P3`) and, when only the operator can decide it, `needs-decision`.
These six labels are the whole set: `friction`, `P0`, `P1`, `P2`, `P3` and `needs-decision`.
Agents label only issues they file under this record. No other labels are used. All other issues keep the
[work intake](../../AGENTS.md#work-intake) rule: show the draft, publish on the operator's word.

A filed issue is not permission to build. Building still needs a confirmed Tink, the operator's
typed words or a standing grant.

## Why

The operator approved the autopilot plan on 2026-12-02 with "Approve, agents file friction".
Agents then fix their own papercuts without spending operator attention on each one.

## Revisit if

The operator ranks work in another place, such as a project board, or the friction issues
go unworked for a month.
