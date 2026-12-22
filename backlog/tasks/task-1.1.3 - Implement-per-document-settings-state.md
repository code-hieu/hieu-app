---
id: TASK-1.1.3
title: Implement per-document settings state
status: To Do
assignee: []
created_date: '2026-12-17T07:36:49Z'
updated_date: '2026-12-22T10:56:33Z'
labels: []
dependencies: []
parent_task_id: TASK-1.1
type: feature
ordinal: 5000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Store and merge per-document settings independently by key, including source-language override, default target language, and document-specific reading or layout preferences. Settings must project into queryable SQLite state and rebuild from event replay.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Document settings are stored per document and setting key and merge as LWW ordered by lamport counter and event hash.
- [ ] #2 Concurrent updates to different setting keys preserve both changes; concurrent updates to one key settle deterministically across replicas.
- [ ] #3 Clearing a setting is represented explicitly and merges consistently.
- [ ] #4 Settings are materialized in SQLite and rebuild identically from event replay.
- [ ] #5 Tests cover setting, updating, clearing, concurrent different keys, concurrent same keys, and event replay.
<!-- AC:END -->
