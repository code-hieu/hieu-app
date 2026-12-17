---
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
Book creation references a unique book ID and content-addressed blob hash. Deletion records a tombstone and restore writes a newer explicit version. User metadata overrides and per-book settings are independent LWW fields ordered by Lamport counter then event hash, with settings keyed per book and setting name rather than stored as one blob. Parsed book metadata is never synced separately.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Deletions and edits converge deterministically; concurrent changes to different settings survive; tombstone garbage collection needs a later policy; derived metadata always reflects the current extractor version.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Hard deletes; whole-book last-writer-wins snapshots; syncing derived metadata alongside blobs.
<!-- SECTION:ALTERNATIVES:END -->

