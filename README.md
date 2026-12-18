# char_grid_sprite

A small, zero-dependency Rust parser for plaintext character-grid sprite sheets. It decodes a single-character color palette followed by rectangular text grids into row-major RGBA8 pixels.

Works in `no_std` environments (with `alloc`) and uses `#![forbid(unsafe_code)]`.

## Format

A sprite sheet file has a palette header followed by one or more sprite grids:

```text
 Plaintext sprite format: lines starting with a space are ignored

. = transparent
0 = #000000
6 = #C2C3C7
7 = #FFF1E8
d = #83769C

 ========================================
 SHOWCASE  (1 sprite)
 ========================================

 Showcase 05
..2..1..
.72221d.
.2777d1.
2226d111
```

Parsing rules:

- Any line starting with an ASCII space (`' '`) is ignored, regardless of where it appears in the file (header comments, section dividers, sprite labels, or mid-grid notes).
- The palette starts at the first non-blank, non-ignored line. Each line has the form `<char> = <#RRGGBB | transparent>`. Hex digits may be uppercase or lowercase, and keys cannot be `' '`, control characters, or duplicated.
- One or more empty lines end the palette and separate consecutive sprites.
- Each sprite is a non-empty rectangular grid with 1 character (Unicode scalar value) per pixel.
- Both `\n` and `\r\n` line endings, an optional leading UTF-8 BOM, and EOF without a trailing newline are accepted.

## Usage

Add the crate to `Cargo.toml`:

```toml
[dependencies]
char_grid_sprite = "0.1"
```

For `no_std` targets (disables `from_file`, `from_reader`, `LoadError`, and `std::error::Error` impls):

```toml
[dependencies]
char_grid_sprite = { version = "0.1", default-features = false }
```

### Parsing a whole sheet

`SpriteSheet::parse` (or `from_file` / `from_reader` when `std` is enabled) decodes the entire sheet into a single contiguous `Vec<Rgba>` buffer and indexes sprites with zero-copy `SpriteRef` views:

```rust
use char_grid_sprite::{Rgba, SpriteSheet};

fn main() -> Result<(), char_grid_sprite::LoadError> {
    let sheet = SpriteSheet::from_file("item_sprites.txt")?;
    println!("Loaded {} sprites ({} pixels)", sheet.len(), sheet.total_pixels());

    let first = sheet.sprite(0);
    assert_eq!(first.dimensions(), (8, 8));

    // Coordinates are top-left origin: (0, 0) is the top-left pixel.
    let top_left = first.pixel(0, 0);
    if !top_left.is_transparent() {
        println!("Top-left color: {top_left}");
    }

    // Export row-major [r, g, b, a, ...] bytes for a texture upload or image encoder.
    let rgba_bytes = first.to_rgba_bytes();
    assert_eq!(rgba_bytes.len(), (first.width() * first.height() * 4) as usize);

    // Or access a single sprite's RGBA pixel slice directly without allocating.
    let px: &[Rgba] = first.pixels();
    assert_eq!(px.len(), 64);

    Ok(())
}
```

You can also parse directly from `&str` or `&[u8]` with `SpriteSheet::parse` and `SpriteSheet::parse_bytes`.

### Streaming into a reusable buffer

If you want to upload sprites straight into a texture atlas or process large files without keeping the full decoded sheet in memory, `StreamParser` decodes one sprite at a time into a scratch `Vec<Rgba>`:

```rust
use char_grid_sprite::StreamParser;

let src = "
. = transparent
8 = #FF004D
f = #FFCCAA

 0
..88..
.8ff8.
";

let mut parser = StreamParser::parse(src)?;
let mut scratch = Vec::new();

while let Some((width, height)) = parser.next_into(&mut scratch)? {
    // Space-prefixed lines immediately above a grid are exposed as an optional label.
    let label = parser.preceding_comment().unwrap_or("<unnamed>");
    println!("{label}: {width}x{height} -> {} pixels", scratch.len());
}
# Ok::<(), char_grid_sprite::ParseError>(())
```

`StreamParser` also implements `Iterator<Item = Result<Sprite, ParseError>>` if you prefer owned `Sprite` values.

### Preceding comment labels

Although lines starting with `' '` are ignored by the format, sprite sheets often put a name or ID right above each grid (such as ` Showcase 05` or ` 0`). `StreamParser::preceding_comment()` keeps the trimmed text of the last space-prefixed line in the same block before the current sprite, and clears it on blank lines—so section banners followed by a blank line do not leak onto the first sprite in a section.

### Reusing a palette across separate grids

If your palette lives in a separate file or is built in code, you can parse the palette on its own or pass one into `StreamParser::with_palette`:

```rust
use char_grid_sprite::{Palette, Rgba, StreamParser};

let mut palette = Palette::new();
palette.insert('.', Rgba::TRANSPARENT);
palette.insert('#', Rgba::rgb(0xFF, 0xF1, 0xE8));

let mut parser = StreamParser::with_palette(palette, ".#.\n###\n");
let sprite = parser.next_sprite().unwrap()?;
assert_eq!(sprite.dimensions(), (3, 2));
# Ok::<(), char_grid_sprite::ParseError>(())
```

`Palette::parse` and `Palette::parse_bytes` stop at the blank line after the palette header, so you can pass either a standalone palette file or a full sprite sheet to extract only its palette.

## API Overview

| Type | Purpose |
| --- | --- |
| `SpriteSheet` | Owns the parsed `Palette`, `SpriteEntry` table, and a single contiguous `Vec<Rgba>` pixel buffer. |
| `SpriteRef<'a>` | Zero-copy view into a sprite (`dimensions()`, `pixel()`, `get_pixel()`, `row()`, `rows()`, `to_rgba_bytes()`, `write_rgba_bytes()`). |
| `Sprite` | Standalone owned sprite (`to_owned()`, `StreamParser::next_sprite()`, `SpriteSheet::into_sprites()`). |
| `StreamParser<'a>` | Incremental parser supporting zero-allocation `next_into(&mut buf)` and `Iterator`. |
| `Palette` | Character-to-color map (`get()`, `get_ascii()`, `insert()`, `iter()`). |
| `Rgba` | `#[repr(C)]` 4-byte `[r, g, b, a]` color struct (`Rgba::TRANSPARENT`, `Rgba::rgb()`, `is_transparent()`). |
| `ParseError` | Structured error with 1-based `line` and `column` numbers (`MissingPalette`, `InvalidUtf8`, `InvalidPaletteLine`, `InvalidColor`, `DuplicatePaletteChar`, `NonRectangularSprite`, `UnknownPaletteChar`, `DimensionsOverflow`). |
| `LoadError` | Wrapper around `std::io::Error` and `ParseError` for `from_file` / `from_reader` (`std` feature only). |

## Implementation Notes

- **No per-sprite heap allocations in `SpriteSheet`:** Pixels from all sprites live in one `Vec<Rgba>`, pre-sized from the remaining input byte length to avoid reallocations on typical sheets.
- **No `HashMap` in the pixel loop:** `Palette` stores ASCII entries in a `[Rgba; 128]` array + `u128` presence bitmask, with a sorted `Vec<(char, Rgba)>` fallback only if non-ASCII characters are defined. When a sprite row is ASCII (`line.is_ascii()`), the parser validates row length upfront and translates bytes directly through the 128-entry table without UTF-8 decoding.
- **Fused errors:** On any `ParseError` during streaming, partial rows for the failing sprite are truncated back out of the target buffer and subsequent reads yield `None` / `Ok(None)`.

## Development

```sh
cargo test
cargo test --no-default-features
cargo doc --no-deps --open
```

## License

Licensed under the [MIT License](LICENSE).
