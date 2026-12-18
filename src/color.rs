use core::fmt;

/// An unpremultiplied RGBA pixel color with 8 bits per channel.
///
/// Guaranteed to have C-compatible `[r, g, b, a]` byte layout (`#[repr(C)]`, size `4`,
/// alignment `1`). Colors parsed from `#RRGGBB` palette entries always have `a = 255`,
/// while `transparent` entries decode to [`Rgba::TRANSPARENT`] (`[0, 0, 0, 0]`).
///
/// Formatting via [`fmt::Display`] outputs `"transparent"` for [`Rgba::TRANSPARENT`],
/// `"#RRGGBB"` for opaque colors (`a == 255`), and `"#RRGGBBAA"` otherwise.
///
/// # Example
///
/// ```
/// use char_grid_sprite::Rgba;
///
/// let accent = Rgba::rgb(0xFF, 0xA3, 0x00);
/// assert_eq!(accent.to_string(), "#FFA300");
/// assert!(!accent.is_transparent());
/// assert!(Rgba::TRANSPARENT.is_transparent());
/// ```
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgba {
    /// Red channel (`0..=255`).
    pub r: u8,
    /// Green channel (`0..=255`).
    pub g: u8,
    /// Blue channel (`0..=255`).
    pub b: u8,
    /// Alpha channel (`0` = fully transparent, `255` = fully opaque).
    pub a: u8,
}

impl Rgba {
    /// Fully transparent black (`[0, 0, 0, 0]`), matching palette `transparent`.
    pub const TRANSPARENT: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    /// Creates an RGBA color from individual channel values.
    #[inline]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Creates an opaque RGB color (`a = 255`).
    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Returns `true` if the alpha channel is `0` (`a == 0`).
    ///
    /// Note that any color with `a == 0` is considered transparent, even if `r`, `g`, or
    /// `b` are non-zero.
    #[inline]
    pub const fn is_transparent(self) -> bool {
        self.a == 0
    }

    /// Returns all four color channels in `[r, g, b, a]` byte order.
    #[inline]
    pub const fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// Returns the color channels without alpha in `[r, g, b]` byte order.
    #[inline]
    pub const fn to_rgb_array(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    /// Returns all four channels in `[b, g, r, a]` byte order (BGRA, common in
    /// Windows/DirectX and many image APIs).
    ///
    /// ```
    /// use char_grid_sprite::Rgba;
    ///
    /// assert_eq!(Rgba::new(1, 2, 3, 4).to_bgra_array(), [3, 2, 1, 4]);
    /// ```
    #[inline]
    pub const fn to_bgra_array(self) -> [u8; 4] {
        [self.b, self.g, self.r, self.a]
    }

    /// Returns all four channels as normalized floats in `[0.0, 1.0]`, in
    /// `[r, g, b, a]` order.
    ///
    /// ```
    /// use char_grid_sprite::Rgba;
    ///
    /// assert_eq!(Rgba::rgb(255, 0, 0).to_f32_array(), [1.0, 0.0, 0.0, 1.0]);
    /// ```
    #[inline]
    pub fn to_f32_array(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }

    /// Packs the color into a `u32` as `0xAARRGGBB`.
    ///
    /// ```
    /// use char_grid_sprite::Rgba;
    ///
    /// assert_eq!(Rgba::new(0x11, 0x22, 0x33, 0x44).to_argb_u32(), 0x4411_2233);
    /// ```
    #[inline]
    pub const fn to_argb_u32(self) -> u32 {
        ((self.a as u32) << 24) | ((self.r as u32) << 16) | ((self.g as u32) << 8) | self.b as u32
    }

    /// Packs the color into a `u32` as `0xRRGGBBAA`.
    ///
    /// ```
    /// use char_grid_sprite::Rgba;
    ///
    /// assert_eq!(Rgba::new(0x11, 0x22, 0x33, 0x44).to_rgba_u32(), 0x1122_3344);
    /// ```
    #[inline]
    pub const fn to_rgba_u32(self) -> u32 {
        ((self.r as u32) << 24) | ((self.g as u32) << 16) | ((self.b as u32) << 8) | self.a as u32
    }
}

impl From<[u8; 4]> for Rgba {
    #[inline]
    fn from([r, g, b, a]: [u8; 4]) -> Self {
        Self { r, g, b, a }
    }
}

impl From<Rgba> for [u8; 4] {
    #[inline]
    fn from(c: Rgba) -> Self {
        [c.r, c.g, c.b, c.a]
    }
}

/// Converts an `(r, g, b, a)` tuple into an [`Rgba`].
impl From<(u8, u8, u8, u8)> for Rgba {
    #[inline]
    fn from((r, g, b, a): (u8, u8, u8, u8)) -> Self {
        Self { r, g, b, a }
    }
}

/// Converts an opaque `[r, g, b]` array into an [`Rgba`] with `a = 255`.
impl From<[u8; 3]> for Rgba {
    #[inline]
    fn from([r, g, b]: [u8; 3]) -> Self {
        Self::rgb(r, g, b)
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::TRANSPARENT {
            f.write_str("transparent")
        } else if self.a == 255 {
            write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            write!(
                f,
                "#{:02X}{:02X}{:02X}{:02X}",
                self.r, self.g, self.b, self.a
            )
        }
    }
}

#[inline]
const fn parse_hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[inline]
pub(crate) fn parse_hex_rgb(bytes: &[u8]) -> Option<Rgba> {
    if bytes.len() != 7 || bytes[0] != b'#' {
        return None;
    }
    let r = (parse_hex_digit(bytes[1])? << 4) | parse_hex_digit(bytes[2])?;
    let g = (parse_hex_digit(bytes[3])? << 4) | parse_hex_digit(bytes[4])?;
    let b = (parse_hex_digit(bytes[5])? << 4) | parse_hex_digit(bytes[6])?;
    Some(Rgba::rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    #[test]
    fn display_formats_transparent_opaque_and_translucent() {
        assert_eq!(Rgba::TRANSPARENT.to_string(), "transparent");
        assert_eq!(Rgba::rgb(0xC2, 0xC3, 0xC7).to_string(), "#C2C3C7");
        assert_eq!(Rgba::new(0x01, 0x02, 0x03, 0x80).to_string(), "#01020380");
    }

    #[test]
    fn display_only_labels_exact_zero_as_transparent() {
        // Only the exact [0, 0, 0, 0] value displays as "transparent"; other zero-alpha
        // colors keep their channels in the hex output.
        assert_eq!(Rgba::new(9, 0, 0, 0).to_string(), "#09000000");
    }

    #[test]
    fn is_transparent_depends_only_on_alpha() {
        assert!(Rgba::new(255, 255, 255, 0).is_transparent());
        assert!(!Rgba::new(0, 0, 0, 1).is_transparent());
    }

    #[test]
    fn channel_array_conversions_round_trip() {
        let c = Rgba::new(1, 2, 3, 4);
        assert_eq!(c.to_array(), [1, 2, 3, 4]);
        assert_eq!(c.to_rgb_array(), [1, 2, 3]);
        assert_eq!(c.to_bgra_array(), [3, 2, 1, 4]);
        assert_eq!(Rgba::from([1, 2, 3, 4]), c);
        assert_eq!(Rgba::from((1, 2, 3, 4)), c);
        assert_eq!(Rgba::from([1, 2, 3]), Rgba::new(1, 2, 3, 255));
        assert_eq!(<[u8; 4]>::from(c), [1, 2, 3, 4]);
    }

    #[test]
    fn packed_u32_layouts() {
        let c = Rgba::new(0x11, 0x22, 0x33, 0x44);
        assert_eq!(c.to_argb_u32(), 0x4411_2233);
        assert_eq!(c.to_rgba_u32(), 0x1122_3344);
    }

    #[test]
    fn float_conversion_is_normalized() {
        assert_eq!(Rgba::TRANSPARENT.to_f32_array(), [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(Rgba::rgb(255, 0, 0).to_f32_array(), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn hex_parsing_accepts_both_cases() {
        assert_eq!(parse_hex_rgb(b"#c2C3c7"), Some(Rgba::rgb(0xC2, 0xC3, 0xC7)));
        assert_eq!(parse_hex_rgb(b"#FFF1E8"), Some(Rgba::rgb(0xFF, 0xF1, 0xE8)));
    }

    #[test]
    fn hex_parsing_rejects_malformed_input() {
        assert_eq!(parse_hex_rgb(b"FFF1E8"), None); // missing '#'
        assert_eq!(parse_hex_rgb(b"#FFF1E"), None); // too short
        assert_eq!(parse_hex_rgb(b"#FFF1E88"), None); // too long
        assert_eq!(parse_hex_rgb(b"#GGF1E8"), None); // non-hex digit
        assert_eq!(parse_hex_rgb(b"#FFF1E\xFF"), None); // non-ASCII byte
    }
}
