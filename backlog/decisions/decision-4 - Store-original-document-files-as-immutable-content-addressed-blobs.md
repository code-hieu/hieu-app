---
updated_date: '2026-12-22T10:56:32Z'
title: Store original document files as immutable content-addressed blobs
id: decision-4
date: '2026-12-17T07:45:36Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Documents are imported or copied across devices and may be transferred while synchronization is offline. Different devices must agree on identical file content, downloads must be verifiable, and parsed data can change when extractors evolve.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Address original EPUB and TXT bytes by their SHA-256 content hash, use that same SHA-256 as the document identity (DocumentId), store each blob once and immutably in SQLite, deduplicate identical content, and verify hashes on storage, retrieval, and transfer. Identical bytes imported independently on different devices therefore refer to the same document and share its settings and translations. Keep parsed plaintext, source maps, segmentation spans, thumbnails, and other derived caches device-local and rebuildable.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Blob transfer is deduplicated, verifiable, and conflict-free; offline duplicate imports converge to one document and shared translation history; exact-byte identity means different editions or re-encoded files are distinct documents and need a higher-level work grouping if desired; deletion needs reference tracking and garbage collection; storage abstractions can later use server object storage or filesystem caches; extractor changes require cache rebuilds rather than synced migrations.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Store document files inside mutable document documents; synchronize extracted text instead of original bytes; filesystem-only blob storage without SQLite metadata.
<!-- SECTION:ALTERNATIVES:END -->

