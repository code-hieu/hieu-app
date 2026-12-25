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
