---
updated_date: '2026-12-21T10:07:42Z'
id: decision-3
title: Keep sync core independent of storage and transport
date: '2026-12-17T07:45:19Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
The sync engine must run in the app on Android (the primary target), desktop, and a possible future iOS client, on a central server, and later between peers without divergent implementations. Local persistence is SQLite, while server storage and network transport may change independently.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Separate a pure sync core for event encoding and hashing, Lamport and version-vector state, CRDT merge rules, protocol messages, and the sync state machine from SQLite storage adapters and HTTP or peer-to-peer transport adapters. Replicas exchange missing events by version vector and blobs by content hash; the server is a durable relay and blob store, not the authority for mutation ordering.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
The same engine is used across Android, desktop, future iOS, the server, and peers, and can be tested with in-memory replicas; authentication and transport remain replaceable; protocol messages require explicit versioning; peer discovery and peer authorization remain future work.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Server-authoritative sync endpoints; SQLite and HTTP tightly coupled inside sync logic; synchronizing through a Git repository.
<!-- SECTION:ALTERNATIVES:END -->

