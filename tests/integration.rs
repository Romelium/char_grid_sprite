use char_grid_sprite::{Palette, ParseError, Rgba, SpriteSheet, StreamParser};

const ITEM_SAMPLE: &str = "
 Plaintext sprite format: test header

. = transparent
0 = #000000
1 = #1D2B53
2 = #7E2553
5 = #5F574F
6 = #C2C3C7
7 = #FFF1E8
d = #83769C

 ========================================
 SHOWCASE  (2 sprites)
 ========================================

 Showcase 05
..2..1..
.72221d.
.2777d1.
2226d111
7726d1dd
..26d1..
..26d1..
..66dd..


 Armor 01
677..66d
166d5dd0
";

#[test]
fn parses_item_style_sheet_and_pixels() {
    let sheet = SpriteSheet::parse(ITEM_SAMPLE).unwrap();

    assert_eq!(sheet.palette().len(), 8);
    assert!(sheet.palette().is_ascii_only());
    assert_eq!(sheet.len(), 2);

    let s0 = sheet.sprite(0);
    assert_eq!(s0.dimensions(), (8, 8));
    assert_eq!(s0.pixel(0, 0), Rgba::TRANSPARENT);
    assert_eq!(s0.pixel(2, 0), Rgba::rgb(0x7E, 0x25, 0x53));
    assert_eq!(s0.pixel(5, 0), Rgba::rgb(0x1D, 0x2B, 0x53));
    assert_eq!(s0.pixel(1, 1), Rgba::rgb(0xFF, 0xF1, 0xE8));
    assert_eq!(s0.pixel(6, 1), Rgba::rgb(0x83, 0x76, 0x9C));
    assert_eq!(s0.rows().len(), 8);
    assert_eq!(s0.to_rgba_bytes().len(), 8 * 8 * 4);

    let s1 = sheet.sprite(1);
    assert_eq!(s1.dimensions(), (8, 2));
    assert_eq!(s1.pixel(0, 0), Rgba::rgb(0xC2, 0xC3, 0xC7));
    assert_eq!(s1.pixel(7, 1), Rgba::rgb(0x00, 0x00, 0x00));
}

#[test]
fn streaming_reuses_buffer_and_reads_labels() {
    let input = "\
. = transparent
8 = #FF004D
7 = #FFF1E8
4 = #AB5236
f = #FFCCAA
0 = #000000
a = #FFEC27
c = #29ADFF
9 = #FFA300
1 = #1D2B53
d = #83769C
2 = #7E2553

 0
...8887.
...88888
..4f40f.
..4ff44f
...4fff.
.88acc9.
7.cccc1d
..4...2.


 1
........
..8888..";

    let mut parser = StreamParser::parse(input).unwrap();
    let mut buf = Vec::new();

    let dims0 = parser.next_into(&mut buf).unwrap().unwrap();
    assert_eq!(dims0, (8, 8));
    assert_eq!(parser.preceding_comment(), Some("0"));
    assert_eq!(buf[3], Rgba::rgb(0xFF, 0x00, 0x4D));
    assert_eq!(buf[2 * 8 + 5], Rgba::rgb(0x00, 0x00, 0x00));
    let cap_after_first = buf.capacity();

    let dims1 = parser.next_into(&mut buf).unwrap().unwrap();
    assert_eq!(dims1, (8, 2));
    assert_eq!(parser.preceding_comment(), Some("1"));
    assert_eq!(buf.len(), 16);
    assert_eq!(buf.capacity(), cap_after_first);

    assert_eq!(parser.next_into(&mut buf).unwrap(), None);
    assert_eq!(parser.preceding_comment(), None);
}

#[test]
fn supports_crlf_bom_and_ignored_lines_inside_grids() {
    let input = "\u{FEFF}\r\n comment\r\n\r\n. = transparent\r\n# = #ff00aa\r\n\r\n.#\r\n ignored mid-sprite\r\n#.\r\n";
    let sheet = SpriteSheet::parse(input).unwrap();
    assert_eq!(sheet.len(), 1);
    let sp = sheet.sprite(0);
    assert_eq!(sp.dimensions(), (2, 2));
    assert_eq!(sp.pixel(1, 0), Rgba::rgb(0xFF, 0x00, 0xAA));
    assert_eq!(sp.pixel(0, 1), Rgba::rgb(0xFF, 0x00, 0xAA));
}

#[test]
fn supports_unicode_palette_and_mixed_rows() {
    let input = "\
· = transparent
█ = #123456
x = #654321

·█·
xxx
";
    let sheet = SpriteSheet::parse(input).unwrap();
    assert!(!sheet.palette().is_ascii_only());
    let sp = sheet.sprite(0);
    assert_eq!(sp.dimensions(), (3, 2));
    assert_eq!(sp.pixel(1, 0), Rgba::rgb(0x12, 0x34, 0x56));
    assert_eq!(sp.pixel(0, 1), Rgba::rgb(0x65, 0x43, 0x21));
}

#[test]
fn custom_palette_with_alpha_one_avoids_sentinel_collision() {
    let mut palette = Palette::new();
    palette.insert('.', Rgba::new(10, 20, 30, 1));
    palette.insert('X', Rgba::rgb(255, 255, 255));

    let mut parser = StreamParser::with_palette(palette, ".X\nX.\n");
    let sprite = parser.next().unwrap().unwrap();
    assert_eq!(sprite.pixel(0, 0), Rgba::new(10, 20, 30, 1));
    assert_eq!(sprite.pixel(1, 0), Rgba::rgb(255, 255, 255));
}

#[test]
fn reports_accurate_errors() {
    assert_eq!(SpriteSheet::parse(""), Err(ParseError::MissingPalette));
    assert_eq!(
        SpriteSheet::parse(" only comments\n\n"),
        Err(ParseError::MissingPalette)
    );
    assert_eq!(
        SpriteSheet::parse("ab = #000000\n"),
        Err(ParseError::InvalidPaletteLine { line: 1 })
    );
    assert_eq!(
        SpriteSheet::parse("a = #12345\n"),
        Err(ParseError::InvalidColor { line: 1 })
    );
    assert_eq!(
        SpriteSheet::parse(". = transparent\n. = #000000\n"),
        Err(ParseError::DuplicatePaletteChar { line: 2, ch: '.' })
    );
    assert_eq!(
        SpriteSheet::parse(". = transparent\n0 = #000000\n\n.0.\n.0\n"),
        Err(ParseError::NonRectangularSprite {
            line: 5,
            expected_width: 3,
            actual_width: 2,
        })
    );
    assert_eq!(
        SpriteSheet::parse(". = transparent\n0 = #000000\n\n.0?\n"),
        Err(ParseError::UnknownPaletteChar {
            line: 4,
            column: 3,
            ch: '?',
        })
    );
    assert_eq!(
        SpriteSheet::parse_bytes(b". = transparent\n\n\xFF\n"),
        Err(ParseError::InvalidUtf8 { line: 3 })
    );
}

#[cfg(feature = "std")]
#[test]
fn reads_from_std_io_reader() {
    let data = ". = transparent\n0 = #000000\n\n.0\n0.\n";
    let sheet = SpriteSheet::from_reader(data.as_bytes()).unwrap();
    assert_eq!(sheet.len(), 1);
    assert_eq!(sheet.sprite(0).dimensions(), (2, 2));
}
