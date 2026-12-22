---
id: TASK-1.2
title: Translation state
status: To Do
assignee: []
created_date: '2026-12-21T10:23:14Z'
updated_date: '2026-12-22T10:56:33Z'
labels: []
dependencies: []
parent_task_id: TASK-1
type: feature
ordinal: 6000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Covers synced translation records keyed by document, source and target languages, and source text, including replacement and deletion semantics, provenance fields, and materialized query state. Uses the keyed LWW Option register policy from decision-8.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Translation keys and values have an explicit serializable domain representation and merge policy documented in the Sync State Plan.
- [ ] #2 Translation creation, replacement, deletion, and provenance updates merge deterministically across replicas using Lamport counter and event hash ordering.
- [ ] #3 Translation state materializes into queryable SQLite projections and rebuilds identically from event replay.
- [ ] #4 Concurrent offline translation changes converge without merge dialogs and retain losing updates in event history.
<!-- AC:END -->
