use alloc::vec::Vec;
use core::iter::FusedIterator;

use crate::color::Rgba;
#[cfg(feature = "std")]
use crate::error::LoadError;
use crate::error::ParseError;
use crate::palette::Palette;

#[inline]
fn write_pixels_as_rgba_bytes(pixels: &[Rgba], dst: &mut [u8]) {
    let needed = pixels
        .len()
        .checked_mul(4)
        .expect("pixel byte length overflow");
    assert!(
        dst.len() >= needed,
        "destination slice too small: expected at least {needed} bytes, got {}",
        dst.len()
    );
    for (i, &px) in pixels.iter().enumerate() {
        let offset = i * 4;
        dst[offset] = px.r;
        dst[offset + 1] = px.g;
        dst[offset + 2] = px.b;
        dst[offset + 3] = px.a;
    }
}

#[inline]
fn pixels_to_rgba_bytes(pixels: &[Rgba]) -> Vec<u8> {
    let byte_len = pixels
        .len()
        .checked_mul(4)
        .expect("pixel byte length overflow");
    let mut out = alloc::vec![0u8; byte_len];
    write_pixels_as_rgba_bytes(pixels, &mut out);
    out
}

/// Iterator over the pixel rows of a sprite from top (`y = 0`) to bottom.
///
/// Implements [`DoubleEndedIterator`] to allow bottom-to-top iteration via `.rev()`.
#[derive(Clone, Debug)]
pub struct RowsIter<'a> {
    remaining: &'a [Rgba],
    width: usize,
}

impl<'a> RowsIter<'a> {
    #[inline]
    fn new(pixels: &'a [Rgba], width: u32) -> Self {
        Self {
            remaining: pixels,
            width: width as usize,
        }
    }
}

impl<'a> Iterator for RowsIter<'a> {
    type Item = &'a [Rgba];

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.width == 0 || self.remaining.is_empty() {
            return None;
        }
        let (row, rest) = self.remaining.split_at(self.width);
        self.remaining = rest;
        Some(row)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.remaining.len().checked_div(self.width).unwrap_or(0);
        (n, Some(n))
    }
}

impl DoubleEndedIterator for RowsIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.width == 0 || self.remaining.is_empty() {
            return None;
        }
        let split = self.remaining.len() - self.width;
        let (rest, row) = self.remaining.split_at(split);
        self.remaining = rest;
        Some(row)
    }
}

impl ExactSizeIterator for RowsIter<'_> {}
impl FusedIterator for RowsIter<'_> {}

/// Borrowed, zero-copy view of a single row-major sprite inside a [`SpriteSheet`] or
/// [`Sprite`].
///
/// Coordinate `(0, 0)` is the top-left corner, with `x` increasing right and `y` down.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SpriteRef<'a> {
    width: u32,
    height: u32,
    pixels: &'a [Rgba],
}

impl<'a> SpriteRef<'a> {
    /// Creates a borrowed sprite view if `pixels.len() == width * height`, or returns
    /// `None` if the dimensions overflow or do not match `pixels.len()`.
    #[inline]
    pub fn from_pixels(width: u32, height: u32, pixels: &'a [Rgba]) -> Option<Self> {
        let expected = usize::try_from(width)
            .ok()
            .and_then(|w| usize::try_from(height).ok()?.checked_mul(w))?;
        if pixels.len() == expected {
            Some(Self {
                width,
                height,
                pixels,
            })
        } else {
            None
        }
    }

    /// Sprite width in pixels.
    #[inline]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Sprite height in pixels.
    #[inline]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// `(width, height)` in pixels.
    #[inline]
    pub const fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Row-major slice of all pixels (`width * height`).
    #[inline]
    pub const fn pixels(&self) -> &'a [Rgba] {
        self.pixels
    }

    /// Returns the pixel at `(x, y)` or `None` if out of bounds.
    #[inline]
    pub fn get_pixel(&self, x: u32, y: u32) -> Option<Rgba> {
        if x < self.width && y < self.height {
            let idx = (y as usize) * (self.width as usize) + (x as usize);
            Some(self.pixels[idx])
        } else {
            None
        }
    }

    /// Returns the pixel at `(x, y)`.
    ///
    /// # Panics
    ///
    /// Panics if `x >= self.width()` or `y >= self.height()`.
    #[inline]
    pub fn pixel(&self, x: u32, y: u32) -> Rgba {
        self.get_pixel(x, y).unwrap_or_else(|| {
            panic!(
                "pixel coordinates ({x}, {y}) out of bounds for {}x{} sprite",
                self.width, self.height
            )
        })
    }

    /// Returns row `y` (top = `0`) as a pixel slice, or `None` if `y >= self.height()`.
    #[inline]
    pub fn row(&self, y: u32) -> Option<&'a [Rgba]> {
        if y < self.height {
            let w = self.width as usize;
            let start = (y as usize) * w;
            Some(&self.pixels[start..start + w])
        } else {
            None
        }
    }

    /// Iterates over pixel rows from top to bottom.
    #[inline]
    pub fn rows(&self) -> RowsIter<'a> {
        RowsIter::new(self.pixels, self.width)
    }

    /// Clones this sprite into an owned [`Sprite`].
    #[inline]
    pub fn to_owned(&self) -> Sprite {
        Sprite {
            width: self.width,
            height: self.height,
            pixels: self.pixels.to_vec(),
        }
    }

    /// Allocates and returns packed RGBA8 bytes (`[r, g, b, a, ...]`, length
    /// `4 * width * height`).
    ///
    /// # Panics
    ///
    /// Panics if `pixels().len() * 4` overflows `usize`.
    pub fn to_rgba_bytes(&self) -> Vec<u8> {
        pixels_to_rgba_bytes(self.pixels)
    }

    /// Copies packed RGBA8 bytes (`[r, g, b, a, ...]`) into `dst`.
    ///
    /// # Panics
    ///
    /// Panics if `dst.len() < 4 * self.pixels().len()`.
    pub fn write_rgba_bytes(&self, dst: &mut [u8]) {
        write_pixels_as_rgba_bytes(self.pixels, dst);
    }
}

/// Owned, decoded sprite in row-major RGBA8 order.
///
/// Coordinate `(0, 0)` is the top-left corner. Obtained from [`SpriteRef::to_owned`],
/// [`StreamParser::next_sprite`](crate::StreamParser::next_sprite), or [`SpriteSheet::into_sprites`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    width: u32,
    height: u32,
    pixels: Vec<Rgba>,
}

impl Sprite {
    /// Creates an owned sprite if `pixels.len() == width * height`, or returns `None` if
    /// the dimensions overflow or do not match `pixels.len()`.
    #[inline]
    pub fn from_pixels(width: u32, height: u32, pixels: Vec<Rgba>) -> Option<Self> {
        let expected = usize::try_from(width)
            .ok()
            .and_then(|w| usize::try_from(height).ok()?.checked_mul(w))?;
        if pixels.len() == expected {
            Some(Self {
                width,
                height,
                pixels,
            })
        } else {
            None
        }
    }

    pub(crate) fn from_raw_parts(width: u32, height: u32, pixels: Vec<Rgba>) -> Self {
        debug_assert_eq!(pixels.len(), (width as usize) * (height as usize));
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Returns a borrowed view of this sprite.
    #[inline]
    pub fn as_ref(&self) -> SpriteRef<'_> {
        SpriteRef {
            width: self.width,
            height: self.height,
            pixels: &self.pixels,
        }
    }

    /// Sprite width in pixels.
    #[inline]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Sprite height in pixels.
    #[inline]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// `(width, height)` in pixels.
    #[inline]
    pub const fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Row-major slice of all pixels (`width * height`).
    #[inline]
    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }

    /// Consumes the sprite and returns the underlying pixel buffer.
    #[inline]
    pub fn into_pixels(self) -> Vec<Rgba> {
        self.pixels
    }

    /// Returns the pixel at `(x, y)` or `None` if out of bounds.
    #[inline]
    pub fn get_pixel(&self, x: u32, y: u32) -> Option<Rgba> {
        self.as_ref().get_pixel(x, y)
    }

    /// Returns the pixel at `(x, y)`.
    ///
    /// # Panics
    ///
    /// Panics if `x >= self.width()` or `y >= self.height()`.
    #[inline]
    pub fn pixel(&self, x: u32, y: u32) -> Rgba {
        self.as_ref().pixel(x, y)
    }

    /// Returns row `y` (top = `0`) as a pixel slice, or `None` if `y >= self.height()`.
    #[inline]
    pub fn row(&self, y: u32) -> Option<&[Rgba]> {
        self.as_ref().row(y)
    }

    /// Iterates over pixel rows from top to bottom.
    #[inline]
    pub fn rows(&self) -> RowsIter<'_> {
        RowsIter::new(&self.pixels, self.width)
    }

    /// Allocates and returns packed RGBA8 bytes (`[r, g, b, a, ...]`, length
    /// `4 * width * height`).
    ///
    /// # Panics
    ///
    /// Panics if `pixels().len() * 4` overflows `usize`.
    pub fn to_rgba_bytes(&self) -> Vec<u8> {
        pixels_to_rgba_bytes(&self.pixels)
    }

    /// Copies packed RGBA8 bytes (`[r, g, b, a, ...]`) into `dst`.
    ///
    /// # Panics
    ///
    /// Panics if `dst.len() < 4 * self.pixels().len()`.
    pub fn write_rgba_bytes(&self, dst: &mut [u8]) {
        write_pixels_as_rgba_bytes(&self.pixels, dst);
    }
}

/// Descriptor locating a single sprite inside a [`SpriteSheet`]'s contiguous pixel slab.
///
/// See [`SpriteSheet::entries`] and [`SpriteSheet::pixels`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SpriteEntry {
    offset: usize,
    width: u32,
    height: u32,
}

impl SpriteEntry {
    #[inline]
    pub(crate) const fn new(offset: usize, width: u32, height: u32) -> Self {
        Self {
            offset,
            width,
            height,
        }
    }

    /// Start index into [`SpriteSheet::pixels`].
    #[inline]
    pub const fn offset(&self) -> usize {
        self.offset
    }

    /// Sprite width in pixels.
    #[inline]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Sprite height in pixels.
    #[inline]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Total pixel count (`width * height`).
    #[inline]
    pub const fn pixel_count(&self) -> usize {
        (self.width as usize) * (self.height as usize)
    }
}

/// A parsed plaintext sprite sheet storing all decoded pixels in one contiguous allocation.
///
/// Instead of allocating a separate `Vec<Rgba>` for every sprite, `SpriteSheet` packs all
/// sprites back-to-back into [`SpriteSheet::pixels`] and indexes them via
/// [`SpriteSheet::entries`]. Call [`SpriteSheet::get`], [`SpriteSheet::sprite`], or
/// [`SpriteSheet::sprites`] to access sprites without copying.
///
/// # Example
///
/// ```
/// use char_grid_sprite::{Rgba, SpriteSheet};
///
/// let sheet = SpriteSheet::parse(". = transparent\n0 = #000000\n\n.0\n0.\n")?;
/// assert_eq!(sheet.len(), 1);
/// assert_eq!(sheet.sprite(0).pixel(1, 0), Rgba::rgb(0, 0, 0));
/// assert_eq!(sheet.sprite(0).pixel(0, 0), Rgba::TRANSPARENT);
/// # Ok::<(), char_grid_sprite::ParseError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteSheet {
    palette: Palette,
    entries: Vec<SpriteEntry>,
    pixels: Vec<Rgba>,
}

impl SpriteSheet {
    #[inline]
    pub(crate) fn from_parts(
        palette: Palette,
        entries: Vec<SpriteEntry>,
        pixels: Vec<Rgba>,
    ) -> Self {
        Self {
            palette,
            entries,
            pixels,
        }
    }

    /// Parses an entire plaintext sprite sheet from a UTF-8 string into a contiguous slab.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the palette is missing or invalid, any sprite row is
    /// non-rectangular, or a grid references an undefined palette character.
    pub fn parse(input: &str) -> Result<Self, ParseError> {
        Self::parse_bytes(input.as_bytes())
    }

    /// Parses an entire plaintext sprite sheet from raw bytes.
    ///
    /// Strips an optional leading UTF-8 BOM and validates UTF-8 on palette lines and any
    /// non-ASCII sprite rows (ASCII rows are validated in one vectorized pass).
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on malformed palettes, invalid UTF-8, non-rectangular rows,
    /// or unknown characters.
    pub fn parse_bytes(input: &[u8]) -> Result<Self, ParseError> {
        crate::parser::parse_sheet_bytes(input)
    }

    /// Reads all bytes from `reader` and parses a [`SpriteSheet`].
    ///
    /// Available when the `std` feature is enabled.
    ///
    /// # Errors
    ///
    /// Returns [`LoadError::Io`] if reading fails, or [`LoadError::Parse`] if parsing fails.
    #[cfg(feature = "std")]
    pub fn from_reader<R: std::io::Read>(mut reader: R) -> Result<Self, LoadError> {
        let mut buf = Vec::new();
        reader.read_to_end(&mut buf)?;
        Ok(Self::parse_bytes(&buf)?)
    }

    /// Reads a file from `path` and parses a [`SpriteSheet`].
    ///
    /// Available when the `std` feature is enabled.
    ///
    /// # Errors
    ///
    /// Returns [`LoadError::Io`] if the file cannot be read, or [`LoadError::Parse`] if
    /// parsing fails.
    ///
    /// # Example
    ///
    /// ```no_run
    /// # #[cfg(feature = "std")]
    /// # fn main() -> Result<(), char_grid_sprite::LoadError> {
    /// use char_grid_sprite::SpriteSheet;
    ///
    /// let sheet = SpriteSheet::from_file("item_sprites.txt")?;
    /// println!("{} sprites, {} pixels", sheet.len(), sheet.total_pixels());
    /// # Ok(())
    /// # }
    /// # #[cfg(not(feature = "std"))]
    /// # fn main() {}
    /// ```
    #[cfg(feature = "std")]
    pub fn from_file(path: impl AsRef<std::path::Path>) -> Result<Self, LoadError> {
        let bytes = std::fs::read(path)?;
        Ok(Self::parse_bytes(&bytes)?)
    }

    /// Returns the parsed color palette.
    #[inline]
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// Returns the number of sprites in the sheet.
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the sheet contains zero sprites.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns slice metadata for all sprites in order.
    #[inline]
    pub fn entries(&self) -> &[SpriteEntry] {
        &self.entries
    }

    /// Returns the contiguous pixel buffer containing all sprites back-to-back.
    #[inline]
    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }

    /// Returns the total number of decoded pixels across all sprites.
    #[inline]
    pub fn total_pixels(&self) -> usize {
        self.pixels.len()
    }

    /// Returns a zero-copy view of sprite `index`, or `None` if out of bounds.
    #[inline]
    pub fn get(&self, index: usize) -> Option<SpriteRef<'_>> {
        let entry = self.entries.get(index)?;
        let len = entry.pixel_count();
        Some(SpriteRef {
            width: entry.width,
            height: entry.height,
            pixels: &self.pixels[entry.offset..entry.offset + len],
        })
    }

    /// Returns a zero-copy view of sprite `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index >= self.len()`.
    #[inline]
    pub fn sprite(&self, index: usize) -> SpriteRef<'_> {
        self.get(index).unwrap_or_else(|| {
            panic!(
                "sprite index {index} out of bounds for sheet of length {}",
                self.entries.len()
            )
        })
    }

    /// Iterates over all sprites in the sheet as zero-copy [`SpriteRef`] views.
    #[inline]
    pub fn sprites(&self) -> SpritesIter<'_> {
        SpritesIter {
            entries: self.entries.iter(),
            pixels: &self.pixels,
        }
    }

    /// Splits the sheet into independent owned [`Sprite`] instances.
    pub fn into_sprites(self) -> Vec<Sprite> {
        let mut out = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let len = entry.pixel_count();
            let slice = &self.pixels[entry.offset..entry.offset + len];
            out.push(Sprite::from_raw_parts(
                entry.width,
                entry.height,
                slice.to_vec(),
            ));
        }
        out
    }

    /// Converts the entire contiguous pixel slab into packed RGBA8 bytes (`4 * total_pixels()`
    /// bytes).
    ///
    /// # Panics
    ///
    /// Panics if `total_pixels() * 4` overflows `usize`.
    pub fn to_rgba_bytes(&self) -> Vec<u8> {
        pixels_to_rgba_bytes(&self.pixels)
    }
}

impl<'a> IntoIterator for &'a SpriteSheet {
    type Item = SpriteRef<'a>;
    type IntoIter = SpritesIter<'a>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.sprites()
    }
}

/// Iterator over zero-copy [`SpriteRef`] views yielded by [`SpriteSheet::sprites`].
#[derive(Clone, Debug)]
pub struct SpritesIter<'a> {
    entries: core::slice::Iter<'a, SpriteEntry>,
    pixels: &'a [Rgba],
}

impl<'a> Iterator for SpritesIter<'a> {
    type Item = SpriteRef<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let entry = self.entries.next()?;
        let len = entry.pixel_count();
        Some(SpriteRef {
            width: entry.width,
            height: entry.height,
            pixels: &self.pixels[entry.offset..entry.offset + len],
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.entries.size_hint()
    }
}

impl<'a> DoubleEndedIterator for SpritesIter<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        let entry = self.entries.next_back()?;
        let len = entry.pixel_count();
        Some(SpriteRef {
            width: entry.width,
            height: entry.height,
            pixels: &self.pixels[entry.offset..entry.offset + len],
        })
    }
}

impl ExactSizeIterator for SpritesIter<'_> {}
impl FusedIterator for SpritesIter<'_> {}
