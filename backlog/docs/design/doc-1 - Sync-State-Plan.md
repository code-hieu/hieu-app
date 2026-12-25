---
id: doc-1
title: Sync State Plan
type: specification
created_date: '2026-12-17T07:40:15Z'
updated_date: '2026-12-25T08:03:05Z'
---
# Sync State Plan

For LWW fields, compare `(lamport_counter, event_hash)` lexicographically as unsigned values; the highest version wins. Wall-clock timestamps are informational only and never determine merge ordering.

| Field name / description | Scope | Merge algorithm |
|---|---|---|
| Device actor ID and sync stream identity | Per replica | Immutable; generated on install or restore fork; validate actor sequence uniqueness; conflicting `(actor_id, seq)` with different event hashes is rejected |
| Device display name and platform label | Per device | LWW per field with `(lamport_counter, event_hash)` |
| Device last-seen metadata | Per device | Informational LWW metadata; never used for conflict ordering |
| Document blob (original EPUB/TXT bytes) | Per document / content-addressed | Immutable content-addressed blob by SHA-256; identical hashes deduplicate; transfer and verify bytes |
| Document record (content-derived document ID = SHA-256 of original bytes, format, import metadata) | Per document / library | DocumentId is the blob SHA-256; identical bytes imported on different devices are the same document; immutable creation data; deletion via tombstone |
| Document deletion and restore | Per document | Tombstone/restore register resolved deterministically; deleting hides the document; explicit restore or re-import of the same content writes a newer visibility version; translations remain keyed to the content-derived document ID until a GC policy removes them |
| Derived document metadata (title, author, language parsed from blob) | Per document | Derived locally from the blob; not synced separately |
| Document metadata overrides (user title, cover, etc.) | Per document | LWW per field with `(lamport_counter, event_hash)` |
| Document settings (source-language override, default target language, document-specific layout/reading settings) | Per document | LWW per setting key with `(lamport_counter, event_hash)` |
| Last read position | Per document, per device | Per-device position register keyed by device/actor; each device owns its own value; never one global LWW scalar; other devices' values are suggestions for continuing |
| Furthest read position | Per document | Monotonic maximum over ordered source anchors; never decreases |
| Explicit bookmarks (anchor, label, color) | Per document | Unique-ID set; add/remove via tombstones; LWW per field for mutable labels/colors |
| Highlights, annotations, and notes (future) | Per document | Unique-ID set with tombstones and anchored ranges; LWW per field for content/style |
| Library collections, shelves, tags, favorites, and manual order (if added) | Per library | Unique-ID sets with tombstones; LWW per membership/order field |
| Translations (keyed by content-derived document ID, source and target languages, source text; optionally context hash/anchor) | Per document, language pair, and source text | Per-key LWW register of `Option<Translation>` with `(lamport_counter, event_hash)`; create/replace stores `Some`, delete stores `None`; losing updates remain in event history |
| Translation provenance and metadata (provider, model, prompt version, manual-edit flag) | Per translation | LWW per mutable field with `(lamport_counter, event_hash)`; immutable provenance can remain creation data |
| Translation-service profile metadata (provider type, endpoint, model, non-secret options, display name) | Per provider profile / library | LWW per field with `(lamport_counter, event_hash)`; device-specific endpoint overrides may remain local |
| Translation-service credentials and API keys | Per user/library or device-local | Not synced in plaintext event log; default device-local; optional client-side-encrypted secret vault with separate key management and rotation |
| Selected default translation service/model | Global (optionally device override) | LWW with `(lamport_counter, event_hash)` |
| Device-local provider details (localhost URLs, local model identifiers, hardware settings) | Per device | Not synced |
| Global synced settings (font family, font size, color scheme, defaults, translation display preferences) | User/library global | LWW per setting key with `(lamport_counter, event_hash)`; merge settings as individual keys, not one blob |
| Device-local settings (window geometry, zoom, keyboard shortcuts, cache limits, network settings) | Per device | Not synced |
| Paid-service account, subscription, credits, and usage | Server-authoritative | Read-only server state; not a CRDT/LWW field |
| Sync metadata (event log, version vectors, Lamport state, peer cursors, local actor sequence) | Per replica / library | Append-only content-addressed event log; deterministic protocol state; never user-visible merge input |
| Derived document caches (plaintext, source maps, segmentation spans, thumbnails, search indexes) | Per device/document cache | Not synced; rebuild from the document blob and application code |
| Blob download cache, pending sync queue, transient viewport, undo stack, search history | Per device | Not synced or ephemeral local state |

## Actor lifecycle

Each writable local library store has one immutable actor ID, generated as a random UUIDv4. It identifies the authoring event stream, not a user, device credential, or synchronization peer.

Create a new actor ID when:

- initializing a new writable local library store;
- creating another independent library store, even on the same device;
- restoring a backup or cloning a store that may coexist with another writable copy;
- making a read-only copy writable while its source might still write.

Retain the actor ID when:

- restarting or upgrading the app;
- moving a store when no writable copy remains;
- synchronizing or changing device display metadata or account.

Never reset or reuse an actor's sequence. A peer that only transfers events does not need an actor ID until it initializes its own writable store.
