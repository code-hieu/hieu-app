---
id: TASK-1.2.1
title: Implement translation creation, updating, and deletion
status: To Do
assignee: []
created_date: '2026-12-21T10:23:19Z'
updated_date: '2026-12-22T10:56:33Z'
labels: []
dependencies: []
parent_task_id: TASK-1.2
type: feature
ordinal: 7000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Implement the core translation state operations using keyed LWW Option registers: key translations by content-derived document ID, language pair, and source text (deciding context-key handling as needed), create or replace a translation with Some, delete with None, include provenance and manual-edit metadata, and materialize the current state from events.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Translations can be created, replaced, and deleted through domain events using the content-derived document ID, language pair, source text key, and Option register representation.
- [ ] #2 Create and replace store a keyed Some value; delete stores an equivalent None update that prevents resurrection by older replicas.
- [ ] #3 Concurrent replacements and deletions converge deterministically using Lamport counter and event hash ordering, with losing updates retained in event history.
- [ ] #4 Provenance and manual-edit metadata are represented without overwriting newer translation content.
- [ ] #5 Current translation state can be materialized from the event history and replaying duplicate or reordered events produces the same result.
- [ ] #6 Tests cover creation, replacement, deletion, concurrent replace/delete, provenance updates, duplicate events, and reordered events.
<!-- AC:END -->
