# Event schema fixtures

Each fixture records one canonical event body and its content hash:

- `<event_type>.v<schema_version>.cbor`: exact canonical event body bytes.
- `<event_type>.v<schema_version>.sha256`: lowercase hexadecimal SHA-256,
  followed by a newline.

The event body contains the fixed envelope array and payload. Tests construct
the corresponding current payload with fixed envelope metadata and compare the
result byte-for-byte against the committed files.

These files are read-only test assets. Tests must never regenerate or rewrite
them.

## Versioning policy

- Committed fixtures are immutable. Tests must never rewrite them.
- Any wire-visible payload change requires a new schema version and new
  `<event_type>.v<new>.cbor` / `.sha256` fixtures.
- Existing fixtures and decoders for older schema versions remain in place.
- A new production event type adds a v1 fixture as part of its implementation.
- Golden bytes catch wire-format changes. Semantic constraints that do not alter
  encoded bytes still require direct tests and review.
