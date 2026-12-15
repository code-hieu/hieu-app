# TODO

## Document

- [ ] Read EPUB `dc:language` metadata into `DocumentMetadata::language`
      (currently `Archive::open` always sets it to `None`). Keep it
      `Option<LanguageTag>` so missing metadata remains distinct from `und`.

## Translation

- [ ] Preserve sanitized provider error messages across all providers, attaching
      them to the relevant `TranslationError` variants so users can see issues
      such as billing or configuration problems. Sanitize centrally by extracting
      structured provider messages, stripping control characters, truncating by
      character count, redacting configured secrets, and never logging raw bodies.
- [ ] Parse Gemini quota/rate-limit `RetryInfo.retryDelay` from
      `error.details` in addition to HTTP `Retry-After`.
