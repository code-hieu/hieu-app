---
id: decision-2
title: Order LWW fields by Lamport counter then event hash
date: '2026-12-17T07:45:03Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Wall clocks can be wrong, offline, or skewed, and device clocks must not determine merge outcomes. Concurrent updates from different devices can also carry the same Lamport counter.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
For fields using LWW, compare tuples of lamport_counter and event_hash lexicographically as unsigned values; the highest version wins. Local mutations increment the replica Lamport counter; received events advance it to at least their counter. Wall-clock timestamps are display metadata only. Event hashes cover the event actor, sequence number, Lamport counter, and updates.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Every replica converges deterministically and clock skew cannot alter outcomes. Concurrent conflicts have an arbitrary but uniform hash-based winner, with losing updates retained in event history. High-frequency or user-sensitive state such as reading position must use domain-specific merge rules instead of global LWW.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Wall-clock timestamps; hybrid logical clocks; actor-ID tie-breaking; trusted time-service attestations; vector clocks with custom conflict resolution.
<!-- SECTION:ALTERNATIVES:END -->

