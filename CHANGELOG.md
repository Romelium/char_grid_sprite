# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Plaintext character-grid sprite parser with `SpriteSheet`, `StreamParser`, `Palette`,
  and `Rgba` types.
- `no_std` support (with `alloc`) via `default-features = false`.
- Unit tests for palette, color, and error modules, plus integration tests.
- `examples/inspect_sheet.rs` demonstrating whole-sheet parsing.
