# Operations

Part of the [requirements catalog](README.md). Operations covers what an
operator needs to run Strata. Operability matters as much as features: running
a system costs more over its lifetime than building it. OPS-01, OPS-04, OPS-05
and OPS-07 come from the founding research; the others follow from the decision
to build for self-hosters.

## OPS-01 — Containerized deployment · `must`

All services ship as container images with a compose stack that keeps its data
across restarts and rebuilds.

## OPS-02 — Guided first setup · `must`

A new installation leads the operator to a first administrator account and a
working configuration. No default passwords.

## OPS-03 — Safe upgrades · `must`

Upgrades migrate the database automatically. Release notes name every manual
step, and a failed migration leaves the previous state recoverable (see STORE-08).

## OPS-04 — High availability · `later`

Redundant operation is possible for operators who need it. It is a cost/benefit
decision of the operator, not a precondition for running Strata.

## OPS-05 — License hygiene · `must`

Dependencies and optional sidecar services are compatible with
AGPL-3.0-or-later, and their licenses are documented.

## OPS-06 — Languages · `should`

The interface is translatable and available in English and German.

## OPS-07 — Data protection documentation · `should`

The operator documentation describes which personal data is stored, where it
lives, how long logs are kept, and how a person's data can be exported or removed.
