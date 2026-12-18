use alloc::vec::Vec;
use core::iter::FusedIterator;

use crate::color::Rgba;
use crate::error::ParseError;

pub(crate) const UNDEFINED_ALPHA_SENTINEL: u8 = 1;

/// Mapping from single-character keys to [`Rgba`] pixel colors.
///
/// Uses an inline 128-entry table + `u128` bitmask for zero-allocation O(1)
/// ASCII lookups, plus a compact sorted fallback for non-ASCII Unicode characters.
///
/// # Example
///
/// ```
/// use char_grid_sprite::{Palette, Rgba};
///
/// let palette = Palette::parse(". = transparent\n0 = #000000\n")?;
/// assert_eq!(palette.len(), 2);
/// assert_eq!(palette.get('.'), Some(Rgba::TRANSPARENT));
/// assert_eq!(palette.get('0'), Some(Rgba::rgb(0, 0, 0)));
/// assert_eq!(palette.get('?'), None);
/// # Ok::<(), char_grid_sprite::ParseError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    ascii_colors: [Rgba; 128],
    ascii_present: u128,
    non_ascii: Vec<(char, Rgba)>,
}

impl Palette {
    /// Creates an empty palette.
    #[inline]
    pub const fn new() -> Self {
        Self {
            ascii_colors: [Rgba::TRANSPARENT; 128],
            ascii_present: 0,
            non_ascii: Vec::new(),
        }
    }

    /// Parses the palette header section from a UTF-8 string.
    ///
    /// Leading blank lines and `' '`-prefixed comment lines are skipped. Parsing stops at
    /// the first blank line after at least one palette entry (or at EOF), so an entire
    /// sprite sheet string may be passed to extract only its palette.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if no palette entries exist, a palette line is malformed,
    /// a color is invalid, or a key is defined twice.
    pub fn parse(input: &str) -> Result<Self, ParseError> {
        Self::parse_bytes(input.as_bytes())
    }

    /// Parses the palette header section from raw bytes.
    ///
    /// Behaves identically to [`Palette::parse`], additionally validating UTF-8 on
    /// palette lines and stripping an optional leading UTF-8 BOM.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] on invalid UTF-8, missing/malformed palette definitions,
    /// invalid colors, or duplicate keys.
    pub fn parse_bytes(input: &[u8]) -> Result<Self, ParseError> {
        let (palette, _, _, _) = crate::parser::parse_palette_section(input)?;
        Ok(palette)
    }

    /// Looks up the color assigned to `ch`, or returns `None` if undefined.
    #[inline]
    pub fn get(&self, ch: char) -> Option<Rgba> {
        if ch.is_ascii() {
            self.get_ascii(ch as u8)
        } else {
            self.get_non_ascii(ch)
        }
    }

    /// Looks up the color assigned to an ASCII byte (`0..=127`), returning `None` for
    /// bytes `>= 128` or undefined keys.
    #[inline]
    pub fn get_ascii(&self, byte: u8) -> Option<Rgba> {
        if byte < 128 && (self.ascii_present & (1u128 << byte)) != 0 {
            Some(self.ascii_colors[(byte & 0x7F) as usize])
        } else {
            None
        }
    }

    #[cold]
    fn get_non_ascii(&self, ch: char) -> Option<Rgba> {
        if self.non_ascii.len() <= 16 {
            self.non_ascii
                .iter()
                .find(|&&(k, _)| k == ch)
                .map(|&(_, c)| c)
        } else {
            self.non_ascii
                .binary_search_by_key(&ch, |&(k, _)| k)
                .ok()
                .map(|i| self.non_ascii[i].1)
        }
    }

    /// Inserts or replaces the color for `ch`, returning the previous color if `ch` was
    /// already defined.
    pub fn insert(&mut self, ch: char, color: Rgba) -> Option<Rgba> {
        if ch.is_ascii() {
            let idx = (ch as u8) & 0x7F;
            let mask = 1u128 << idx;
            let prev = if (self.ascii_present & mask) != 0 {
                Some(self.ascii_colors[idx as usize])
            } else {
                None
            };
            self.ascii_present |= mask;
            self.ascii_colors[idx as usize] = color;
            prev
        } else {
            match self.non_ascii.binary_search_by_key(&ch, |&(k, _)| k) {
                Ok(pos) => {
                    let prev = self.non_ascii[pos].1;
                    self.non_ascii[pos].1 = color;
                    Some(prev)
                }
                Err(pos) => {
                    self.non_ascii.insert(pos, (ch, color));
                    None
                }
            }
        }
    }

    /// Returns `true` if `ch` has an entry in the palette.
    #[inline]
    pub fn contains(&self, ch: char) -> bool {
        self.get(ch).is_some()
    }

    /// Returns the number of entries in the palette.
    #[inline]
    pub fn len(&self) -> usize {
        self.ascii_present.count_ones() as usize + self.non_ascii.len()
    }

    /// Returns `true` if the palette contains no entries.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.ascii_present == 0 && self.non_ascii.is_empty()
    }

    /// Returns `true` if all keys in the palette are ASCII (`0..=127`).
    #[inline]
    pub fn is_ascii_only(&self) -> bool {
        self.non_ascii.is_empty()
    }

    /// Iterates over all `(char, Rgba)` entries in deterministic scalar order
    /// (ascending ASCII keys followed by ascending non-ASCII keys).
    #[inline]
    pub fn iter(&self) -> PaletteIter<'_> {
        PaletteIter {
            palette: self,
            remaining_ascii: self.ascii_present,
            non_ascii_idx: 0,
        }
    }

    pub(crate) fn build_fast_lut(&self) -> (bool, [Rgba; 128]) {
        let mut lut = [Rgba::new(0, 0, 0, UNDEFINED_ALPHA_SENTINEL); 128];
        let mut rem = self.ascii_present;
        while rem != 0 {
            let bit = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            let color = self.ascii_colors[bit & 0x7F];
            if color.a == UNDEFINED_ALPHA_SENTINEL {
                return (false, lut);
            }
            lut[bit & 0x7F] = color;
        }
        (true, lut)
    }
}

impl Default for Palette {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoIterator for &'a Palette {
    type Item = (char, Rgba);
    type IntoIter = PaletteIter<'a>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Iterator over `(char, Rgba)` entries yielded by [`Palette::iter`].
#[derive(Clone, Debug)]
pub struct PaletteIter<'a> {
    palette: &'a Palette,
    remaining_ascii: u128,
    non_ascii_idx: usize,
}

impl Iterator for PaletteIter<'_> {
    type Item = (char, Rgba);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining_ascii != 0 {
            let bit = self.remaining_ascii.trailing_zeros() as u8;
            self.remaining_ascii &= self.remaining_ascii - 1;
            return Some((
                bit as char,
                self.palette.ascii_colors[(bit & 0x7F) as usize],
            ));
        }
        if self.non_ascii_idx < self.palette.non_ascii.len() {
            let item = self.palette.non_ascii[self.non_ascii_idx];
            self.non_ascii_idx += 1;
            return Some(item);
        }
        None
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.remaining_ascii.count_ones() as usize
            + (self.palette.non_ascii.len() - self.non_ascii_idx);
        (rem, Some(rem))
    }
}

impl ExactSizeIterator for PaletteIter<'_> {}
impl FusedIterator for PaletteIter<'_> {}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn new_palette_is_empty() {
        let p = Palette::new();
        assert!(p.is_empty());
        assert_eq!(p.len(), 0);
        assert!(p.is_ascii_only());
        assert_eq!(p.get('.'), None);
        assert_eq!(Palette::default(), p);
    }

    #[test]
    fn insert_returns_previous_value_for_ascii_keys() {
        let mut p = Palette::new();
        assert_eq!(p.insert('a', Rgba::rgb(1, 2, 3)), None);
        assert_eq!(p.insert('a', Rgba::rgb(4, 5, 6)), Some(Rgba::rgb(1, 2, 3)));
        assert_eq!(p.get('a'), Some(Rgba::rgb(4, 5, 6)));
        assert_eq!(p.len(), 1);
    }

    #[test]
    fn insert_and_replace_for_non_ascii_keys() {
        let mut p = Palette::new();
        assert_eq!(p.insert('█', Rgba::rgb(1, 1, 1)), None);
        assert_eq!(p.insert('·', Rgba::rgb(2, 2, 2)), None);
        assert_eq!(p.insert('█', Rgba::rgb(3, 3, 3)), Some(Rgba::rgb(1, 1, 1)));
        assert_eq!(p.get('█'), Some(Rgba::rgb(3, 3, 3)));
        assert_eq!(p.get('·'), Some(Rgba::rgb(2, 2, 2)));
        assert_eq!(p.len(), 2);
        assert!(!p.is_ascii_only());
    }

    #[test]
    fn non_ascii_lookup_works_past_linear_scan_threshold() {
        let mut p = Palette::new();
        // Insert well past the 16-entry linear-scan cutoff to exercise binary search.
        for i in 0..40u32 {
            let ch = char::from_u32(0x100 + i).unwrap();
            p.insert(ch, Rgba::rgb(i as u8, 0, 0));
        }
        for i in 0..40u32 {
            let ch = char::from_u32(0x100 + i).unwrap();
            assert_eq!(p.get(ch), Some(Rgba::rgb(i as u8, 0, 0)));
        }
        assert_eq!(p.get('\u{1FFF}'), None);
        assert_eq!(p.len(), 40);
    }

    #[test]
    fn get_ascii_rejects_bytes_above_127() {
        let mut p = Palette::new();
        p.insert('x', Rgba::rgb(9, 9, 9));
        assert_eq!(p.get_ascii(b'x'), Some(Rgba::rgb(9, 9, 9)));
        assert_eq!(p.get_ascii(0x80), None);
        assert_eq!(p.get_ascii(0xFF), None);
        assert!(p.contains('x'));
        assert!(!p.contains('y'));
    }

    #[test]
    fn iter_yields_ascii_then_non_ascii_in_sorted_order() {
        let mut p = Palette::new();
        p.insert('z', Rgba::rgb(0, 0, 1));
        p.insert('█', Rgba::rgb(0, 0, 2));
        p.insert('.', Rgba::TRANSPARENT);
        p.insert('a', Rgba::rgb(0, 0, 3));
        p.insert('·', Rgba::rgb(0, 0, 4));

        let items: alloc::vec::Vec<(char, Rgba)> = p.iter().collect();
        assert_eq!(
            items,
            vec![
                ('.', Rgba::TRANSPARENT),
                ('a', Rgba::rgb(0, 0, 3)),
                ('z', Rgba::rgb(0, 0, 1)),
                ('·', Rgba::rgb(0, 0, 4)),
                ('█', Rgba::rgb(0, 0, 2)),
            ]
        );
    }

    #[test]
    fn iter_size_hint_is_exact() {
        let mut p = Palette::new();
        p.insert('a', Rgba::rgb(0, 0, 0));
        p.insert('é', Rgba::rgb(0, 0, 0));
        let mut it = p.iter();
        assert_eq!(it.len(), 2);
        it.next();
        assert_eq!(it.len(), 1);
        it.next();
        assert_eq!(it.next(), None);
        assert_eq!(it.next(), None); // fused
    }

    #[test]
    fn fast_lut_is_valid_without_sentinel_alpha() {
        let mut p = Palette::new();
        p.insert('.', Rgba::TRANSPARENT);
        p.insert('a', Rgba::rgb(1, 2, 3));
        let (ok, lut) = p.build_fast_lut();
        assert!(ok);
        assert_eq!(lut[b'a' as usize], Rgba::rgb(1, 2, 3));
        assert_eq!(lut[b'.' as usize], Rgba::TRANSPARENT);
    }

    #[test]
    fn fast_lut_is_rejected_when_color_collides_with_sentinel() {
        let mut p = Palette::new();
        p.insert('a', Rgba::new(0, 0, 0, UNDEFINED_ALPHA_SENTINEL));
        let (ok, _) = p.build_fast_lut();
        assert!(!ok);
    }

    #[test]
    fn parse_stops_at_blank_line_after_palette() {
        let p = Palette::parse(". = transparent\n0 = #000000\n\n 1\n1.\n").unwrap();
        assert_eq!(p.len(), 2);
        assert!(!p.contains('1'));
    }

    #[test]
    fn parse_bytes_strips_bom_and_accepts_crlf() {
        let mut input = alloc::vec::Vec::new();
        input.extend_from_slice(b"\xEF\xBB\xBF");
        input.extend_from_slice(b"a = #FFFFFF\r\n");
        let p = Palette::parse_bytes(&input).unwrap();
        assert_eq!(p.get('a'), Some(Rgba::rgb(255, 255, 255)));
    }

    #[test]
    fn parse_rejects_empty_input_and_duplicates() {
        assert_eq!(Palette::parse(""), Err(ParseError::MissingPalette));
        assert_eq!(
            Palette::parse("a = #000000\na = #111111\n"),
            Err(ParseError::DuplicatePaletteChar { line: 2, ch: 'a' })
        );
    }
}
