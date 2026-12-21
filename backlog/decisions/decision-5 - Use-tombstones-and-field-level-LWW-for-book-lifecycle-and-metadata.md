---
updated_date: '2026-12-21T10:30:02Z'
id: decision-5
title: Use tombstones and field-level LWW for book lifecycle and metadata
date: '2026-12-17T07:45:54Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Book deletion and metadata edits can occur offline on multiple devices; without tombstones an older replica can resurrect deleted data. Parsed EPUB or TXT metadata is derived from immutable blobs, while user overrides and per-book preferences are independently editable.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Book creation is keyed by the content-derived book ID equal to the blob SHA-256, without a separate random ID. Deletion records a tombstone that hides the book; restore or re-import of the same content writes a newer explicit visibility version, and translations remain keyed to the same book ID until a garbage-collection policy removes them. User metadata overrides and per-book settings are independent LWW fields ordered by Lamport counter then event hash, with settings keyed per book and setting name rather than stored as one blob. Parsed book metadata is never synced separately.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Deletions and edits converge deterministically; duplicate uploads on different devices share one book ID, settings, and translations; re-imported content reuses its ID and can surface retained translations again; concurrent changes to different settings survive; tombstone and translation garbage collection need a later policy; derived metadata always reflects the current extractor version.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Hard deletes; whole-book last-writer-wins snapshots; syncing derived metadata alongside blobs.
<!-- SECTION:ALTERNATIVES:END -->

