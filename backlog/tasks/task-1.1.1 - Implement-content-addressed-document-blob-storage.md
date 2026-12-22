---
id: TASK-1.1.1
title: Implement content-addressed document blob storage
status: To Do
assignee: []
created_date: '2026-12-17T07:36:31Z'
updated_date: '2026-12-22T10:56:33Z'
labels: []
dependencies: []
parent_task_id: TASK-1.1
type: feature
ordinal: 3000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Store immutable original EPUB and TXT bytes locally in SQLite keyed by SHA-256 so identical imports deduplicate, blobs can be verified and retrieved reliably, and the storage interface can later be implemented by sync peers and the server.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Original document bytes are stored in SQLite and retrievable by their SHA-256 content hash.
- [ ] #2 Importing identical bytes stores one blob while preserving byte length and media type.
- [ ] #3 Blob retrieval verifies the content hash and rejects corrupted or mismatched data.
- [ ] #4 Blob storage is accessed through a trait or equivalent abstraction usable by app, server, and peer implementations.
- [ ] #5 Tests cover storing, retrieving, deduplicating, detecting missing blobs, and rejecting hash mismatches.
<!-- AC:END -->
