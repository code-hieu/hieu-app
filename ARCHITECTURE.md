# Architecture

Hieu is a cross-platform EPUB and plain-text reading app for language learners,
providing context-aware translations while reading, with offline-first state
syncing. Built with Rust, Tauri, and Svelte.

## Vision and scope

Hieu lets language learners read EPUB and TXT books (and eventually other 
formats) on Android (primary target), desktop, and eventually iOS, with 
context-aware translations of selected text. Selections include surrounding 
words and sentences as context so provider translations fit the passage; 
source anchors tie selections, translations, and reading positions back to 
exact text in the original document.

Translation is provider-based: users configure Anthropic, OpenAI-compatible
Chat Completions, or Gemini endpoints and models, with provider credentials
kept on the device. Requests are bounded by timeouts and retries, and untrusted
provider error text is sanitized before display.

State is offline-first and shared across the ecosystem. Devices edit locally
without a server, then synchronize through a central relay and, later, directly
between peers using the same Rust core on client, server, and peer. To make
divergent offline histories converge without merge dialogs, every synced change
is recorded as an immutable, content-addressed **event**: a hashed, CBOR-encoded
record of what changed, who authored it, and its Lamport clock. CBOR provides a
canonical, compact, verifiable encoding; hashing gives events stable identities
for deduplication and conflict ordering; replaying the log in any order
rebuilds SQLite projections deterministically. Original document files are
likewise stored as immutable SHA-256-addressed blobs, while parsed text and
caches are rebuilt locally.

The `document`, `state`, and `translation` crates contain the core primitives
and provider clients described above; sync transport, materialized projections,
the server, and the Tauri/Svelte application are still under development.


## Components

- `crates/document`: EPUB/ZIP parsing, text extraction with source-location
  mapping, segmentation, and selection.
- `crates/state`: Append-only event model, CBOR codec, and memory/SQLite
  storage backends.
- `crates/translation`: Provider-agnostic translation requests, prompt and
  response handling, error sanitization, retries, and provider clients
  (Anthropic, Chat Completions, Gemini).
- `crates/hieu`: Tauri shell.
- `frontend/`: Svelte UI and Tauri frontend entry point.

## Core rules

- The sync core is independent of storage and transport. The same Rust engine
  must serve Android, desktop, a central server, and future peers; the server
  is a durable relay and blob store, not the authority for mutation ordering.
- Sync events are immutable, content-addressed, and stored in a per-replica
  append-only log. Projections are rebuildable from events and must converge
  under duplicate and reordered delivery.
- Field-level conflicts are ordered by `(lamport_counter, event_hash)`, never
  by wall-clock time. Wall clocks are display metadata only.
- Original document bytes are addressed by SHA-256 and used directly as the
  document identity. Blobs are stored once, immutably, and verified on read and
  transfer. Parsed text, source maps, segmentation, and other derived caches
  are device-local and rebuildable.
- Provider credentials never enter the sync event log. Untrusted provider
  text is sanitized before being stored in errors or displayed.

## State and merge policies

| State | Policy |
|---|---|
| Documents, metadata overrides, per-document settings | Tombstones for deletion; per-field LWW ordered by `(lamport_counter, event_hash)` |
| Reading positions, progress, bookmarks | Per-device last-read positions; monotonic furthest progress; unique-ID bookmark sets with tombstones and LWW mutable fields |
| Translations | Keyed LWW `Option<Translation>` registers: create/replace stores `Some`, delete stores `None` |
| Provider profiles | Non-secret metadata syncs as LWW fields; credentials stay device-local |
| Settings | Global and per-document settings merge as LWW per key; device-local settings, caches, and transient UI state are not synced |

Paid-service account, subscription, credits, and usage data are
server-authoritative read-only state, not CRDT fields.

## Boundaries

`document` extracts plaintext with stable source anchors and language-aware
segmentation. `translation` turns selections and context into provider requests
and returns sanitized errors. `state` owns event encoding, hashing, validation,
and storage through the `EventStorage` trait (memory and SQLite backends). The
`hieu` Tauri shell exposes Rust commands to the Svelte frontend; the frontend
holds no sync or merge logic.

## Deferred work

- Snapshot and compaction policy for append-only event logs.
- Reference tracking and garbage collection for blobs, tombstones, and
  retained translations.
- Encrypted secret vault if cross-device credential sync is added.
- Server and peer transport implementations, protocol versioning, and peer
  authorization.
- Whether context belongs in translation keys (context hash or anchor).
- Coalescing and settle triggers for reading-position writes.
