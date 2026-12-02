# 0003: No feature flags

Status: accepted. Date: 2026-12-02.

## Decision

Do not add a feature flag system. Ship a risky change behind an explicit operator key or a
confirmation screen instead, and roll back with the [rollback runbook](../rollback.md).

## Why

Tinkery is a local terminal app with one operator. [Yohaku article 2](../yohaku.md#2-action-stays-within-explicit-authority)
already makes every action wait for a key that says what it does. A flag would add a hidden
state the operator cannot see on the screen.

## Revisit if

Tinkery gets more than one operator, or a change must ship dark to be measured.
