---
id: decision-4
title: Store original book files as immutable content-addressed blobs
date: '2026-12-17T07:45:36Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Books are imported or copied across devices and may be transferred while synchronization is offline. Different devices must agree on identical file content, downloads must be verifiable, and parsed data can change when extractors evolve.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Address original EPUB and TXT bytes by their SHA-256 content hash, store each blob once and immutably in SQLite, deduplicate identical content, and verify hashes on storage, retrieval, and transfer. Keep parsed plaintext, source maps, segmentation spans, thumbnails, and other derived caches device-local and rebuildable.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Blob transfer is deduplicated, verifiable, and conflict-free; deletion needs reference tracking and garbage collection; storage abstractions can later use server object storage or filesystem caches; extractor changes require cache rebuilds rather than synced migrations.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Store book files inside mutable book documents; synchronize extracted text instead of original bytes; filesystem-only blob storage without SQLite metadata.
<!-- SECTION:ALTERNATIVES:END -->

