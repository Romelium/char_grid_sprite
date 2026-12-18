//! Fast, zero-dependency parser for plaintext character-grid sprite sheets.
//!
//! `char_grid_sprite` decodes text files made of a single-character color palette
//! followed by rectangular character-grid sprites into row-major RGBA8 pixel data.
//!
//! # Plaintext Sprite Format
//!
//! ```text
//!  Any line starting with a space is ignored
//!
//! . = transparent
//! 0 = #000000
//! f = #FFCCAA
//!
//!  Showcase 05
//! ..0f..
//! .0ff0.
//! ```
//!
//! Format rules enforced by the parser:
//!
//! 1. **Ignored lines:** Any line whose first byte is an ASCII space (`' '`) is ignored
//!    anywhere in the file (comments, section banners, sprite labels, etc.).
//! 2. **Palette header:** Begins at the first non-blank, non-ignored line. Each palette
//!    line must have the form `<char> = <#RRGGBB | transparent>` (uppercase or lowercase
//!    hex digits; duplicate keys are rejected).
//! 3. **Blank-line separators:** One or more empty lines separate the palette from the
//!    first sprite, and separate consecutive sprites from one another.
//! 4. **Rectangular grids:** Each sprite consists of one or more non-empty rows of equal
//!    character width (`1` pixel per character). Both `\n` and `\r\n` line endings, an
//!    optional leading UTF-8 BOM, and EOF without a trailing newline are supported.
//!
//! # Parsing Strategies
//!
//! Choose between two zero-`unsafe` parsing APIs depending on your memory model:
//!
//! - [`SpriteSheet`] — parses the entire input into **one contiguous `Vec<Rgba>` slab**
//!   plus a flat `Vec<SpriteEntry>` descriptor table (zero per-sprite heap allocations),
//!   exposing zero-copy [`SpriteRef`] slices.
//! - [`StreamParser`] — parses the palette up front and streams sprites one at a time
//!   into a caller-owned scratch buffer via [`StreamParser::next_into`], eliminating
//!   per-sprite allocations when uploading directly to a GPU atlas or renderer.
//!
//! # Performance Characteristics
//!
//! - **ASCII fast path:** When a sprite row is ASCII (verified with a vectorized byte
//!   check), row width equals byte length and each pixel is decoded via a single index
//!   into an L1-resident `[Rgba; 128]` table—no `HashMap` hashing or UTF-8 char decoding.
//! - **Full Unicode fallback:** Non-ASCII UTF-8 palette keys (e.g. `·`, `█`) are
//!   supported seamlessly on any row that contains multi-byte characters.
//! - **`no_std` ready:** Disable default features (`default-features = false`) to use the
//!   crate in `no_std` environments with `alloc`. Enabling the default `std` feature adds
//!   `SpriteSheet::from_file`, `SpriteSheet::from_reader`, `LoadError`, and
//!   `std::error::Error` implementations.
//!
//! # Examples
//!
//! Parse an entire sheet and inspect sprites via zero-copy views:
//!
//! ```
//! use char_grid_sprite::{Rgba, SpriteSheet};
//!
//! let input = "
//!  example sheet
//! . = transparent
//! 2 = #7E2553
//! 7 = #FFF1E8
//!
//!  Showcase 05
//! .27.
//! 2772
//! ";
//!
//! let sheet = SpriteSheet::parse(input)?;
//! assert_eq!(sheet.len(), 1);
//!
//! let sprite = sheet.sprite(0);
//! assert_eq!(sprite.dimensions(), (4, 2));
//! assert_eq!(sprite.pixel(0, 0), Rgba::TRANSPARENT);
//! assert_eq!(sprite.pixel(1, 0), Rgba::rgb(0x7E, 0x25, 0x53));
//! assert_eq!(sprite.to_rgba_bytes().len(), 4 * 2 * 4);
//! # Ok::<(), char_grid_sprite::ParseError>(())
//! ```
//!
//! Stream sprites into a single reusable buffer (and optionally read preceding comment
//! labels such as sprite names or indices):
//!
//! ```
//! use char_grid_sprite::StreamParser;
//!
//! let input = "\
//! . = transparent
//! 8 = #FF004D
//!
//!  0
//! .8.
//! 888
//! ";
//!
//! let mut parser = StreamParser::parse(input)?;
//! let mut pixels = Vec::new();
//!
//! while let Some((w, h)) = parser.next_into(&mut pixels)? {
//!     assert_eq!((w, h), (3, 2));
//!     assert_eq!(parser.preceding_comment(), Some("0"));
//!     assert_eq!(pixels.len(), 6);
//! }
//! # Ok::<(), char_grid_sprite::ParseError>(())
//! ```

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

extern crate alloc;

mod color;
mod error;
mod palette;
mod parser;
mod sprite;

pub use color::Rgba;
#[cfg(feature = "std")]
pub use error::LoadError;
pub use error::ParseError;
pub use palette::{Palette, PaletteIter};
pub use parser::StreamParser;
pub use sprite::{RowsIter, Sprite, SpriteEntry, SpriteRef, SpriteSheet, SpritesIter};
