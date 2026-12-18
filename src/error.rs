use core::fmt;

/// An error returned while parsing a plaintext sprite sheet or palette.
///
/// All `line` and `column` fields are **1-based** for direct display in editors and
/// diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The input ended without defining any palette entries.
    ///
    /// Returned for empty inputs or files containing only blank lines and space-prefixed
    /// ignored lines.
    MissingPalette,
    /// A non-ignored line contained invalid UTF-8 bytes.
    ///
    /// Note that lines starting with `' '` are ignored as raw bytes and are not checked
    /// for UTF-8 validity.
    InvalidUtf8 {
        /// 1-based line number where the error occurred.
        line: usize,
    },
    /// A palette line did not match `<char> = <#RRGGBB | transparent>`.
    ///
    /// Common causes include multi-character keys before `=`, missing `=`, control
    /// characters as keys, or omitting the blank line separating the palette from the
    /// first sprite grid.
    InvalidPaletteLine {
        /// 1-based line number where the error occurred.
        line: usize,
    },
    /// The right-hand side of a palette line was neither `#RRGGBB` nor `transparent`.
    InvalidColor {
        /// 1-based line number where the error occurred.
        line: usize,
    },
    /// A character key was defined more than once in the palette.
    DuplicatePaletteChar {
        /// 1-based line number of the duplicate definition.
        line: usize,
        /// The duplicated character.
        ch: char,
    },
    /// A sprite row had a different character width than the sprite's first row.
    ///
    /// Width is measured in Unicode scalar values (`char`s), not UTF-8 byte length.
    NonRectangularSprite {
        /// 1-based line number of the mismatched row.
        line: usize,
        /// Width (in characters/pixels) of the sprite's first row.
        expected_width: u32,
        /// Width (in characters/pixels) of the offending row.
        actual_width: u32,
    },
    /// A sprite grid row contained a character not defined in the active [`Palette`](crate::Palette).
    UnknownPaletteChar {
        /// 1-based line number of the offending pixel.
        line: usize,
        /// 1-based character column of the offending pixel.
        column: usize,
        /// The undefined character.
        ch: char,
    },
    /// A sprite's width, height, or `width * height` pixel count overflowed platform limits.
    DimensionsOverflow {
        /// 1-based line number where overflow occurred.
        line: usize,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPalette => write!(f, "missing palette definition"),
            Self::InvalidUtf8 { line } => write!(f, "line {line}: invalid UTF-8"),
            Self::InvalidPaletteLine { line } => {
                write!(
                    f,
                    "line {line}: expected `<char> = <#RRGGBB | transparent>`"
                )
            }
            Self::InvalidColor { line } => {
                write!(f, "line {line}: expected `#RRGGBB` or `transparent`")
            }
            Self::DuplicatePaletteChar { line, ch } => {
                write!(f, "line {line}: duplicate palette entry for '{ch}'")
            }
            Self::NonRectangularSprite {
                line,
                expected_width,
                actual_width,
            } => write!(
                f,
                "line {line}: expected row width {expected_width}, found {actual_width}"
            ),
            Self::UnknownPaletteChar { line, column, ch } => {
                write!(
                    f,
                    "line {line}, column {column}: undefined palette character '{ch}'"
                )
            }
            Self::DimensionsOverflow { line } => {
                write!(f, "line {line}: sprite dimensions exceed supported limits")
            }
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for ParseError {}

/// An error returned while reading a sprite sheet from I/O and parsing it.
///
/// Available when the `std` feature is enabled.
#[cfg(feature = "std")]
#[derive(Debug)]
pub enum LoadError {
    /// Reading bytes from the underlying file or reader failed.
    Io(std::io::Error),
    /// Decoding the read bytes as a plaintext sprite sheet failed.
    Parse(ParseError),
}

#[cfg(feature = "std")]
impl From<std::io::Error> for LoadError {
    #[inline]
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

#[cfg(feature = "std")]
impl From<ParseError> for LoadError {
    #[inline]
    fn from(err: ParseError) -> Self {
        Self::Parse(err)
    }
}

#[cfg(feature = "std")]
impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::Parse(err) => write!(f, "parse error: {err}"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Parse(err) => Some(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    #[test]
    fn parse_error_messages_include_positions() {
        assert_eq!(
            ParseError::MissingPalette.to_string(),
            "missing palette definition"
        );
        assert_eq!(
            ParseError::InvalidUtf8 { line: 3 }.to_string(),
            "line 3: invalid UTF-8"
        );
        assert_eq!(
            ParseError::InvalidPaletteLine { line: 2 }.to_string(),
            "line 2: expected `<char> = <#RRGGBB | transparent>`"
        );
        assert_eq!(
            ParseError::InvalidColor { line: 4 }.to_string(),
            "line 4: expected `#RRGGBB` or `transparent`"
        );
        assert_eq!(
            ParseError::DuplicatePaletteChar { line: 5, ch: 'x' }.to_string(),
            "line 5: duplicate palette entry for 'x'"
        );
        assert_eq!(
            ParseError::NonRectangularSprite {
                line: 9,
                expected_width: 4,
                actual_width: 3
            }
            .to_string(),
            "line 9: expected row width 4, found 3"
        );
        assert_eq!(
            ParseError::UnknownPaletteChar {
                line: 7,
                column: 2,
                ch: '?'
            }
            .to_string(),
            "line 7, column 2: undefined palette character '?'"
        );
        assert_eq!(
            ParseError::DimensionsOverflow { line: 1 }.to_string(),
            "line 1: sprite dimensions exceed supported limits"
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn load_error_wraps_io_and_parse_errors() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "gone");
        let err = LoadError::from(io);
        assert!(err.to_string().starts_with("I/O error: "));
        assert!(std::error::Error::source(&err).is_some());

        let err = LoadError::from(ParseError::MissingPalette);
        assert_eq!(err.to_string(), "parse error: missing palette definition");
        assert!(std::error::Error::source(&err).is_some());
    }
}
