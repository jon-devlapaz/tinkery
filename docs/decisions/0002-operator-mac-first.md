# 0002: Tinkery runs on the operator's Mac

Status: accepted. Date: 2026-12-02.

## Decision

Dogfood and real runs happen on the operator's Mac. Do not change Tinkery or tink-sdlc only
to work around a cloud container: its blocked GraphQL, proxy variables or missing Pi.

## Why

The operator said on 2026-12-02 that Tinkery is not meant for cloud agents yet. Cloud-only
fixes spend review on a setup nobody uses.

## Revisit if

The operator asks for cloud agents to run Tinkery.
