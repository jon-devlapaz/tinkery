# 0004: No scheduled cleanup agents yet

Status: accepted. Date: 2026-12-02.

## Decision

Do not add scheduled agents (daily friction batches, docs pruning, test pruning). Agents work
friction and cleanup issues inside normal tasks, highest priority first.

## Why

A scheduled agent makes model calls. The default model budget is zero
([AGENTS.md guardrails](../../AGENTS.md#guardrails)), and the operator has granted a budget
only for dogfood runs.

## Revisit if

The operator grants a standing model budget for scheduled work.
