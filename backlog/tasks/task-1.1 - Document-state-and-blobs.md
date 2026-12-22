---
id: TASK-1.1
title: Document state and blobs
status: In Progress
assignee: []
created_date: '2026-12-17T07:36:08Z'
updated_date: '2026-12-22T10:56:32Z'
labels: []
dependencies: []
parent_task_id: TASK-1
type: feature
ordinal: 2000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Covers synced document records and immutable original document files: content-addressed storage, content-derived document identity, upload/create, delete/restore tombstones, metadata overrides, and per-document settings. Parsed metadata and derived caches remain local.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Original document files are stored and retrieved by SHA-256 content hash with verification and deduplication.
- [ ] #2 Documents are identified by the SHA-256 content hash so identical bytes imported on different devices converge to one document with shared settings and translations.
- [ ] #3 Document creation, deletion, restoration, metadata overrides, and per-document settings are represented as syncable field updates and materialized in SQLite.
- [ ] #4 Derived document metadata and caches are rebuilt locally and never synced.
<!-- AC:END -->
