---
id: TASK-1.1
title: Book state and blobs
status: In Progress
assignee: []
created_date: '2026-12-17T07:36:08Z'
updated_date: '2026-12-21T10:20:22Z'
labels: []
dependencies: []
parent_task_id: TASK-1
type: feature
ordinal: 2000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Covers synced book records and immutable original book files: content-addressed storage, upload/create, delete/restore tombstones, metadata overrides, and per-book settings. Parsed metadata and derived caches remain local.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Original book files are stored and retrieved by SHA-256 content hash with verification and deduplication.
- [ ] #2 Book creation, deletion, restoration, metadata overrides, and per-book settings are represented as syncable field updates and materialized in SQLite.
- [ ] #3 Derived book metadata and caches are rebuilt locally and never synced.
<!-- AC:END -->
