---
updated_date: '2026-12-22T10:56:32Z'
id: decision-6
title: >-
  Use per-device reading positions, monotonic progress, and tombstoned bookmark
  sets
date: '2026-12-17T07:46:02Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Reading position updates are frequent and inherently device-contextual. A global LWW scalar would arbitrarily favor one device after concurrent offline reading, progress must never move backward, and explicit bookmarks serve a different purpose from the implicit resume point.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Store last-read positions as a per-document, per-device map where each device owns its own value; resume locally and offer other device positions as suggestions. Store furthest-read as a monotonic maximum over ordered source anchors. Store explicit bookmarks and future highlights or notes as unique-ID sets with tombstones and LWW for mutable fields. Commit reading positions on deliberate navigation settle or leaving the reader, while explicit temporary preview modes do not commit. Do not use wall-clock time to select position winners.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Users do not see automatic rewinds or permanent device bias; concurrent bookmarks survive; temporary preview state must be modeled in the reader UI; reading position writes should be coalesced rather than synced on every scroll or page turn.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Global LWW reading position; using furthest-read as the resume point; wall-clock last-device-wins; prompting users to resolve position conflicts.
<!-- SECTION:ALTERNATIVES:END -->

