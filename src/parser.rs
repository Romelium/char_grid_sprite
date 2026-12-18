use alloc::vec::Vec;
use core::iter::FusedIterator;

use crate::color::{parse_hex_rgb, Rgba};
use crate::error::ParseError;
use crate::palette::{Palette, UNDEFINED_ALPHA_SENTINEL};
use crate::sprite::{Sprite, SpriteEntry, SpriteSheet};

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

#[inline]
fn next_line<'a>(rest: &mut &'a [u8], line_num: &mut usize) -> Option<&'a [u8]> {
    if rest.is_empty() {
        return None;
    }
    *line_num += 1;
    match rest.iter().position(|&b| b == b'\n') {
        Some(idx) => {
            let line = &rest[..idx];
            *rest = &rest[idx + 1..];
            Some(line.strip_suffix(b"\r").unwrap_or(line))
        }
        None => {
            let line = *rest;
            *rest = &[];
            Some(line.strip_suffix(b"\r").unwrap_or(line))
        }
    }
}

fn parse_palette_line(line: &[u8], line_num: usize) -> Result<(char, Rgba), ParseError> {
    let line_str =
        core::str::from_utf8(line).map_err(|_| ParseError::InvalidUtf8 { line: line_num })?;
    let mut chars = line_str.chars();
    let ch = chars
        .next()
        .ok_or(ParseError::InvalidPaletteLine { line: line_num })?;
    if ch == ' ' || ch.is_control() {
        return Err(ParseError::InvalidPaletteLine { line: line_num });
    }
    let rest = chars.as_str().trim_start_matches([' ', '\t']);
    let after_eq = rest
        .strip_prefix('=')
        .ok_or(ParseError::InvalidPaletteLine { line: line_num })?;
    let value = after_eq.trim_matches(|c: char| c == ' ' || c == '\t');

    let color = if value == "transparent" {
        Rgba::TRANSPARENT
    } else {
        parse_hex_rgb(value.as_bytes()).ok_or(ParseError::InvalidColor { line: line_num })?
    };

    Ok((ch, color))
}

/// Palette, ASCII lookup table, remaining input, and line count after the palette.
type PaletteSection<'a> = (Palette, [Rgba; 128], &'a [u8], usize);

pub(crate) fn parse_palette_section(input: &[u8]) -> Result<PaletteSection<'_>, ParseError> {
    let mut rest = input.strip_prefix(UTF8_BOM).unwrap_or(input);
    let mut line_num = 0usize;
    let mut palette = Palette::new();
    let mut fast_lut = [Rgba::new(0, 0, 0, UNDEFINED_ALPHA_SENTINEL); 128];

    while let Some(line) = next_line(&mut rest, &mut line_num) {
        if line.is_empty() {
            if !palette.is_empty() {
                break;
            }
            continue;
        }
        if line[0] == b' ' {
            continue;
        }

        let (ch, color) = parse_palette_line(line, line_num)?;
        if palette.insert(ch, color).is_some() {
            return Err(ParseError::DuplicatePaletteChar { line: line_num, ch });
        }
        if ch.is_ascii() {
            fast_lut[(ch as u8 & 0x7F) as usize] = color;
        }
    }

    if palette.is_empty() {
        return Err(ParseError::MissingPalette);
    }

    Ok((palette, fast_lut, rest, line_num))
}

#[inline]
fn decode_ascii_row(
    fast_lut: &[Rgba; 128],
    line: &[u8],
    out: &mut Vec<Rgba>,
    line_num: usize,
) -> Result<(), ParseError> {
    let prev_len = out.len();
    let mut has_unknown = false;

    out.extend(line.iter().map(|&b| {
        let color = fast_lut[(b & 0x7F) as usize];
        has_unknown |= color.a == UNDEFINED_ALPHA_SENTINEL;
        color
    }));

    if has_unknown {
        let (col_idx, &bad_byte) = line
            .iter()
            .enumerate()
            .find(|(_, &b)| fast_lut[(b & 0x7F) as usize].a == UNDEFINED_ALPHA_SENTINEL)
            .unwrap();
        out.truncate(prev_len);
        return Err(ParseError::UnknownPaletteChar {
            line: line_num,
            column: col_idx + 1,
            ch: bad_byte as char,
        });
    }

    Ok(())
}

/// Streaming parser that decodes sprites sequentially from a plaintext sprite sheet.
///
/// Parses the palette header once on construction and then yields one sprite at a time,
/// either into a reusable pixel buffer via [`StreamParser::next_into`] (zero per-sprite
/// heap allocations) or as owned [`Sprite`] values via [`Iterator`].
///
/// On any parse error, the parser fuses (subsequent calls return `Ok(None)` / `None`)
/// and rolls back any partial rows written for the failing sprite.
///
/// # Example
///
/// ```
/// use char_grid_sprite::StreamParser;
///
/// let src = "\
/// . = transparent
/// 1 = #1D2B53
///
///  hero
/// .1.
/// 111
/// ";
///
/// let mut parser = StreamParser::parse(src)?;
/// let mut buf = Vec::new();
/// while let Some((w, h)) = parser.next_into(&mut buf)? {
///     assert_eq!((w, h), (3, 2));
///     assert_eq!(parser.preceding_comment(), Some("hero"));
/// }
/// # Ok::<(), char_grid_sprite::ParseError>(())
/// ```
#[derive(Clone, Debug)]
pub struct StreamParser<'a> {
    rest: &'a [u8],
    line_num: usize,
    palette: Palette,
    fast_lut: [Rgba; 128],
    use_fast_lut: bool,
    pending_label: Option<&'a [u8]>,
    current_label: Option<&'a [u8]>,
}

impl<'a> StreamParser<'a> {
    /// Creates a streaming parser from a UTF-8 string, immediately parsing the palette
    /// header up to the blank line separating it from the sprite grids.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the palette header is missing or malformed.
    pub fn parse(input: &'a str) -> Result<Self, ParseError> {
        Self::parse_bytes(input.as_bytes())
    }

    /// Creates a streaming parser from raw bytes, immediately parsing the palette header
    /// and stripping an optional leading UTF-8 BOM.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the palette header is missing, contains invalid UTF-8,
    /// or is malformed.
    pub fn parse_bytes(input: &'a [u8]) -> Result<Self, ParseError> {
        let (palette, fast_lut, rest, line_num) = parse_palette_section(input)?;
        Ok(Self {
            rest,
            line_num,
            palette,
            fast_lut,
            // Parsed palette colors strictly have alpha 0 or 255, never the sentinel value 1.
            use_fast_lut: true,
            pending_label: None,
            current_label: None,
        })
    }

    /// Creates a streaming parser for sprite grids using a pre-built [`Palette`].
    ///
    /// Expects `input` to begin directly with sprite grids (or leading blank/ignored
    /// lines), without a palette header. Safely disables the single-byte sentinel fast path
    /// if any custom ASCII entry in `palette` uses `a == 1`.
    pub fn with_palette(palette: Palette, input: &'a str) -> Self {
        Self::with_palette_bytes(palette, input.as_bytes())
    }

    /// Creates a streaming parser for raw sprite grid bytes using a pre-built [`Palette`].
    ///
    /// Strips an optional leading UTF-8 BOM and expects `input` to contain only sprite
    /// grids (plus blank or `' '`-prefixed lines).
    pub fn with_palette_bytes(palette: Palette, input: &'a [u8]) -> Self {
        let rest = input.strip_prefix(UTF8_BOM).unwrap_or(input);
        let (use_fast_lut, fast_lut) = palette.build_fast_lut();
        Self {
            rest,
            line_num: 0,
            palette,
            fast_lut,
            use_fast_lut,
            pending_label: None,
            current_label: None,
        }
    }

    /// Returns a reference to the active [`Palette`].
    #[inline]
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// Consumes the parser and returns the active [`Palette`].
    #[inline]
    pub fn into_palette(self) -> Palette {
        self.palette
    }

    /// Returns the 1-based line number most recently read from the input (`0` if no lines
    /// have been read yet).
    #[inline]
    pub fn line_number(&self) -> usize {
        self.line_num
    }

    /// Returns the trimmed text of the last space-prefixed comment line immediately
    /// preceding the most recently decoded sprite, if any.
    ///
    /// Although space-prefixed lines are ignored by the sprite format, sheets commonly
    /// place a sprite's name or index directly above its grid (e.g., ` Showcase 05` or
    /// ` 0`). Blank lines clear any earlier section banner comments, so only a label in
    /// the same non-blank block as the sprite is returned. Returns `None` if no such
    /// comment was present, if the comment was not valid UTF-8, or after EOF.
    #[inline]
    pub fn preceding_comment(&self) -> Option<&'a str> {
        self.current_label
            .and_then(|bytes| core::str::from_utf8(bytes).ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Decodes the next sprite into `buf` (clearing `buf` first).
    ///
    /// Pixels are appended in row-major order (`y * width + x`) with `(0, 0)` at the
    /// top-left. Returns `Ok(Some((width, height)))` if a sprite was decoded, or
    /// `Ok(None)` at EOF. Reusing `buf` across calls avoids per-sprite heap allocations.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if a row is non-rectangular, contains invalid UTF-8, uses an
    /// undefined palette character, or overflows dimension limits. On error, `buf` is
    /// cleared and subsequent calls return `Ok(None)`.
    #[inline]
    pub fn next_into(&mut self, buf: &mut Vec<Rgba>) -> Result<Option<(u32, u32)>, ParseError> {
        buf.clear();
        self.parse_next_sprite(buf)
    }

    /// Decodes and allocates the next owned [`Sprite`], or returns `None` at EOF.
    ///
    /// Equivalent to calling [`Iterator::next`] on the parser. For zero-allocation
    /// decoding, prefer [`StreamParser::next_into`].
    pub fn next_sprite(&mut self) -> Option<Result<Sprite, ParseError>> {
        let mut pixels = Vec::with_capacity(64);
        match self.parse_next_sprite(&mut pixels) {
            Ok(Some((width, height))) => Some(Ok(Sprite::from_raw_parts(width, height, pixels))),
            Ok(None) => None,
            Err(err) => Some(Err(err)),
        }
    }

    #[inline]
    fn decode_first_row(
        &self,
        line: &[u8],
        out: &mut Vec<Rgba>,
        line_num: usize,
    ) -> Result<u32, ParseError> {
        if line.is_ascii() && self.use_fast_lut {
            let width = u32::try_from(line.len())
                .map_err(|_| ParseError::DimensionsOverflow { line: line_num })?;
            decode_ascii_row(&self.fast_lut, line, out, line_num)?;
            Ok(width)
        } else {
            self.decode_general_first_row(line, out, line_num)
        }
    }

    #[inline]
    fn decode_row(
        &self,
        line: &[u8],
        expected_width: u32,
        out: &mut Vec<Rgba>,
        line_num: usize,
    ) -> Result<(), ParseError> {
        if line.is_ascii() && self.use_fast_lut {
            let actual_width = u32::try_from(line.len())
                .map_err(|_| ParseError::DimensionsOverflow { line: line_num })?;
            if actual_width != expected_width {
                return Err(ParseError::NonRectangularSprite {
                    line: line_num,
                    expected_width,
                    actual_width,
                });
            }
            decode_ascii_row(&self.fast_lut, line, out, line_num)
        } else {
            self.decode_general_row(line, expected_width, out, line_num)
        }
    }

    #[cold]
    fn decode_general_first_row(
        &self,
        line: &[u8],
        out: &mut Vec<Rgba>,
        line_num: usize,
    ) -> Result<u32, ParseError> {
        let line_str =
            core::str::from_utf8(line).map_err(|_| ParseError::InvalidUtf8 { line: line_num })?;
        let char_count = line_str.chars().count();
        let width = u32::try_from(char_count)
            .map_err(|_| ParseError::DimensionsOverflow { line: line_num })?;
        let prev_len = out.len();
        out.reserve(char_count);

        for (col_idx, ch) in line_str.chars().enumerate() {
            match self.palette.get(ch) {
                Some(color) => out.push(color),
                None => {
                    out.truncate(prev_len);
                    return Err(ParseError::UnknownPaletteChar {
                        line: line_num,
                        column: col_idx + 1,
                        ch,
                    });
                }
            }
        }
        Ok(width)
    }

    #[cold]
    fn decode_general_row(
        &self,
        line: &[u8],
        expected_width: u32,
        out: &mut Vec<Rgba>,
        line_num: usize,
    ) -> Result<(), ParseError> {
        let line_str =
            core::str::from_utf8(line).map_err(|_| ParseError::InvalidUtf8 { line: line_num })?;
        let char_count = line_str.chars().count();
        let actual_width = u32::try_from(char_count)
            .map_err(|_| ParseError::DimensionsOverflow { line: line_num })?;
        if actual_width != expected_width {
            return Err(ParseError::NonRectangularSprite {
                line: line_num,
                expected_width,
                actual_width,
            });
        }

        let prev_len = out.len();
        out.reserve(char_count);
        for (col_idx, ch) in line_str.chars().enumerate() {
            match self.palette.get(ch) {
                Some(color) => out.push(color),
                None => {
                    out.truncate(prev_len);
                    return Err(ParseError::UnknownPaletteChar {
                        line: line_num,
                        column: col_idx + 1,
                        ch,
                    });
                }
            }
        }
        Ok(())
    }

    pub(crate) fn parse_next_sprite(
        &mut self,
        out: &mut Vec<Rgba>,
    ) -> Result<Option<(u32, u32)>, ParseError> {
        let first_line = loop {
            let Some(line) = next_line(&mut self.rest, &mut self.line_num) else {
                self.current_label = None;
                return Ok(None);
            };
            if line.is_empty() {
                self.pending_label = None;
                continue;
            }
            if line[0] == b' ' {
                self.pending_label = Some(&line[1..]);
                continue;
            }
            break line;
        };

        self.current_label = self.pending_label.take();
        let sprite_start = out.len();

        let width = match self.decode_first_row(first_line, out, self.line_num) {
            Ok(w) => w,
            Err(err) => {
                out.truncate(sprite_start);
                self.rest = &[];
                return Err(err);
            }
        };
        let mut height: u32 = 1;

        while let Some(line) = next_line(&mut self.rest, &mut self.line_num) {
            if line.is_empty() {
                break;
            }
            if line[0] == b' ' {
                continue;
            }
            height = match height.checked_add(1) {
                Some(h) => h,
                None => {
                    out.truncate(sprite_start);
                    self.rest = &[];
                    return Err(ParseError::DimensionsOverflow {
                        line: self.line_num,
                    });
                }
            };
            if let Err(err) = self.decode_row(line, width, out, self.line_num) {
                out.truncate(sprite_start);
                self.rest = &[];
                return Err(err);
            }
        }

        let fits = usize::try_from(width)
            .ok()
            .and_then(|w| usize::try_from(height).ok()?.checked_mul(w))
            .is_some();
        if !fits {
            out.truncate(sprite_start);
            self.rest = &[];
            return Err(ParseError::DimensionsOverflow {
                line: self.line_num,
            });
        }

        Ok(Some((width, height)))
    }
}

impl Iterator for StreamParser<'_> {
    type Item = Result<Sprite, ParseError>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.next_sprite()
    }
}

impl FusedIterator for StreamParser<'_> {}

pub(crate) fn parse_sheet_bytes(input: &[u8]) -> Result<SpriteSheet, ParseError> {
    let mut parser = StreamParser::parse_bytes(input)?;
    let rem_bytes = parser.rest.len();
    let est_pixels = rem_bytes.min(1024 * 1024);
    let est_sprites = (rem_bytes / 64).clamp(16, 16384);

    let mut pixels = Vec::with_capacity(est_pixels);
    let mut entries = Vec::with_capacity(est_sprites);

    loop {
        let offset = pixels.len();
        let Some((width, height)) = parser.parse_next_sprite(&mut pixels)? else {
            break;
        };
        entries.push(SpriteEntry::new(offset, width, height));
    }

    if pixels.capacity() > pixels.len().saturating_mul(4) && pixels.capacity() > 4096 {
        pixels.shrink_to_fit();
    }
    if entries.capacity() > entries.len().saturating_mul(4) && entries.capacity() > 256 {
        entries.shrink_to_fit();
    }

    Ok(SpriteSheet::from_parts(
        parser.into_palette(),
        entries,
        pixels,
    ))
}
