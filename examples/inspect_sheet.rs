//! Parses an inline sprite sheet and prints each sprite's size and pixel colors.
//!
//! Run with: `cargo run --example inspect_sheet`

use char_grid_sprite::{Rgba, SpriteSheet};

const SHEET: &str = "
 Palette: transparent, two reds, and a highlight.

. = transparent
r = #FF004D
R = #7E2553
w = #FFF1E8

 Heart 01
.rr.rr.
rwrRrwr
rrRRRrr
.rrRrr.
..rRr..
...r...

 Dot 02
.w.
www
.w.
";

fn main() -> Result<(), char_grid_sprite::ParseError> {
    let sheet = SpriteSheet::parse(SHEET)?;
    println!(
        "{} sprites, {} pixels, {} palette entries",
        sheet.len(),
        sheet.total_pixels(),
        sheet.palette().len()
    );

    for index in 0..sheet.len() {
        let sprite = sheet.sprite(index);
        let (w, h) = sprite.dimensions();
        println!("\nsprite {index}: {w}x{h}");

        for y in 0..h {
            let row: Vec<String> = (0..w).map(|x| describe(sprite.pixel(x, y))).collect();
            println!("  {}", row.join(" "));
        }
    }

    Ok(())
}

fn describe(color: Rgba) -> String {
    if color.is_transparent() {
        format!("{:>7}", "-")
    } else {
        format!("{:>7}", color.to_string())
    }
}
