# TODO

## Document

- [ ] Read EPUB `dc:language` metadata into `DocumentMetadata::language`
      (currently `Archive::open` always sets it to `None`). Keep it
      `Option<LanguageTag>` so missing metadata remains distinct from `und`.
