---
updated_date: '2026-12-22T10:56:32Z'
id: decision-8
title: Merge translations as keyed LWW Option registers
date: '2026-12-17T07:46:15Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Translations are keyed by document, language pair, and source text; users create, replace, and delete translations while offline. Separate delete and create operations can race and resurrect or hide a newer replacement.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Store each translation key as an LWW register of an optional Translation value ordered by Lamport counter then event hash. Create and replace store Some(Translation); delete stores None. Keep mutable provenance and manual-edit metadata as fields, and include context hash or anchor in the key if context-specific variants are required. Losing updates remain in event history.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Concurrent replacements and deletions settle deterministically and replacement is atomic; natural-key uniqueness applies; whether context belongs in the key remains an explicit domain choice; frequent updates may eventually require log compaction.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Stable translation entity IDs with independent deletion shards; separate delete and create events; keeping multiple translations per model or provider under one source text.
<!-- SECTION:ALTERNATIVES:END -->

