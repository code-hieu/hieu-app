---
id: TASK-1.1.2
title: Implement book creation, deletion, and metadata state events
status: To Do
assignee: []
created_date: '2026-12-17T07:36:46Z'
labels: []
dependencies: []
parent_task_id: TASK-1.1
type: feature
ordinal: 4000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Represent book records and their lifecycle in the sync event model: creation linked to a content-addressed blob, deletion tombstone and explicit restore, and user metadata overrides merged per field. Materialize the book projection from events without syncing derived metadata.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A book can be created referencing an existing content-addressed blob and appears correctly in the materialized books projection.
- [ ] #2 Deleting a book records a tombstone that survives sync and prevents older replicas from resurrecting it; explicit restore writes a newer version.
- [ ] #3 Book metadata overrides merge per field using LWW ordered by lamport counter and event hash.
- [ ] #4 Replaying book events in any order with duplicates produces the same materialized book state.
- [ ] #5 Tests cover create, delete, restore, metadata overrides, duplicate events, and reordered events.
<!-- AC:END -->
