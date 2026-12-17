---
id: decision-7
title: Keep translation provider credentials out of plaintext sync events
date: '2026-12-17T07:46:10Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Provider API keys and credentials are sensitive and device-local. Synced events are replicated to servers or peers and retained in event history, so placing plaintext credentials there would expose them beyond the originating device.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Never store plaintext provider credentials in the sync event log. Keep credentials device-local by default while allowing non-secret provider profile metadata to sync as LWW fields. If cross-device credential sync is added later, use a separately encrypted secret vault with explicit key management, rotation, and deletion semantics. Paid-service account, subscription, credit, and usage data stays server-authoritative.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Synced data cannot leak provider keys; users configure credentials per device until a secure vault exists; local provider endpoints and local model identifiers remain device-local.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Plaintext LWW credential fields; storing provider credentials on the central server; syncing OS keychain entries directly.
<!-- SECTION:ALTERNATIVES:END -->

