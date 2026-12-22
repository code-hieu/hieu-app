---
id: TASK-1.1.2
title: Implement document creation, deletion, and metadata state events
status: To Do
assignee: []
created_date: '2026-12-17T07:36:46Z'
updated_date: '2026-12-22T10:56:33Z'
labels: []
dependencies: []
parent_task_id: TASK-1.1
type: feature
ordinal: 4000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Represent content-addressed document records and their lifecycle in the sync event model: creation with a DocumentId derived from the SHA-256 blob hash, deletion tombstone and explicit restore or re-import visibility, and user metadata overrides merged per field. Materialize the document projection from events without syncing derived metadata.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A document can be created with a DocumentId derived from the SHA-256 of an existing content-addressed blob and appears correctly in the materialized documents projection.
- [ ] #2 Importing identical document bytes on two replicas produces the same DocumentId and converges to one materialized document with shared settings and translations.
- [ ] #3 Deleting a document records a tombstone that survives sync and prevents older replicas from resurrecting it; explicit restore or re-import writes a newer visibility version.
- [ ] #4 Document metadata overrides merge per field using LWW ordered by lamport counter and event hash.
- [ ] #5 Replaying document events in any order with duplicates produces the same materialized document state.
- [ ] #6 Tests cover create, content-hash identity across replicas, delete, restore or re-import, metadata overrides, duplicate events, and reordered events.
<!-- AC:END -->
