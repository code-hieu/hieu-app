# TODO

## Document

- [ ] Read EPUB `dc:language` metadata into `DocumentMetadata::language`
      (currently `Archive::open` always sets it to `None`). Keep it
      `Option<LanguageTag>` so missing metadata remains distinct from `und`.

## Translation

- [ ] Preserve provider refusal messages on `TranslationError::Blocked` where
      providers supply free-text explanations (Chat Completions
      `message.refusal`, Gemini `promptFeedback.blockReasonMessage` and
      candidate `finishMessage`). Keep Anthropic message-less unless a
      dedicated refusal-text field exists, and decide whether to fall back to
      sanitized reason codes.
- [ ] Parse Gemini quota/rate-limit `RetryInfo.retryDelay` from
      `error.details` in addition to HTTP `Retry-After`.
