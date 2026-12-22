---
id: TASK-1
title: Implement local state management and syncing
status: In Progress
assignee: []
created_date: '2026-12-17T07:35:49Z'
updated_date: '2026-12-22T10:56:32Z'
labels: []
dependencies: []
documentation:
  - backlog/docs/design/doc-1 - Sync-State-Plan.md
type: feature
ordinal: 1000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The app needs an offline-first local store for documents, reading state, translations, settings, and device/service configuration that converges across devices and can share the same sync engine between Android (primary target), desktop, future iOS clients, a central server, and future peer-to-peer transports. The state catalog and per-field merge policies are recorded in the Sync State Plan design doc.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 All synced, per-device, derived, and server-authoritative state in the Sync State Plan design doc has an implemented representation and merge policy.
- [ ] #2 Local mutations persist atomically in SQLite alongside content-addressed sync events and materialized projections.
- [ ] #3 The sync core exchanges immutable events and blobs through transport and storage abstractions usable by the app and server.
- [ ] #4 Replicas applying divergent offline histories, duplicate deliveries, and arbitrary delivery order converge to identical user-visible state without merge dialogs.
- [ ] #5 Clock skew or incorrect device clocks cannot alter merge outcomes.
- [ ] #6 Device-local secrets and derived caches remain outside synced state.
<!-- AC:END -->
