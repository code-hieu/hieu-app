---
updated_date: '2026-12-22T10:56:32Z'
title: Use tombstones and field-level LWW for document lifecycle and metadata
id: decision-5
date: '2026-12-17T07:45:54Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Document deletion and metadata edits can occur offline on multiple devices; without tombstones an older replica can resurrect deleted data. Parsed EPUB or TXT metadata is derived from immutable blobs, while user overrides and per-document preferences are independently editable.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Document creation is keyed by the content-derived document ID equal to the blob SHA-256, without a separate random ID. Deletion records a tombstone that hides the document; restore or re-import of the same content writes a newer explicit visibility version, and translations remain keyed to the same document ID until a garbage-collection policy removes them. User metadata overrides and per-document settings are independent LWW fields ordered by Lamport counter then event hash, with settings keyed per document and setting name rather than stored as one blob. Parsed document metadata is never synced separately.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Deletions and edits converge deterministically; duplicate uploads on different devices share one document ID, settings, and translations; re-imported content reuses its ID and can surface retained translations again; concurrent changes to different settings survive; tombstone and translation garbage collection need a later policy; derived metadata always reflects the current extractor version.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Hard deletes; whole-document last-writer-wins snapshots; syncing derived metadata alongside blobs.
<!-- SECTION:ALTERNATIVES:END -->

