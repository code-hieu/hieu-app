---
id: decision-1
title: Use append-only content-addressed events with field-level CRDT materialization
date: '2026-12-17T07:44:38Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Devices must edit offline, synchronize through a server or peers without a central ordering authority, resolve conflicts automatically, and persist locally in SQLite. Whole-entity snapshots and database replication would lose concurrent field changes and couple sync to one storage location.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Store immutable sync events keyed by SHA-256 event hash in a per-replica append-only log; each event carries field-level CRDT updates and Lamport metadata. SQLite stores the event log, local replica state, and materialized projections. Rust code applies events transactionally and updates projections.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Sync is idempotent and storage/transport agnostic; projections are rebuildable from events; append-only growth requires future snapshot or compaction policy; materialization logic must be deterministic and tested with duplicate and reordered histories.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Whole-row LWW snapshots; SQLite database replication; adopting a CRDT library such as Automerge; server-authoritative canonical state.
<!-- SECTION:ALTERNATIVES:END -->

