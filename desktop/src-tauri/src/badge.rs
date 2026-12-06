//! Draws the unread count onto the tray icon (no image or font library: a 3x5 pixel font).

/// Token `accent` (light) and `on-accent` (light): the unread colour of the UI. Kept in step with
/// `design/tokens.json` by hand; the tray sits on Windows' own light or dark taskbar.
const FILL: [u8; 4] = [0x51, 0x63, 0xC4, 0xFF];
const INK: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];

const GLYPH_W: u32 = 3;
const GLYPH_H: u32 = 5;

/// 3x5 glyphs, one row per entry, high bit on the left.
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        _ => [0b000, 0b010, 0b111, 0b010, 0b000], // '+'
    }
}

/// The label for a count: the number up to 9, then "9+".
pub fn label(count: u32) -> String {
    if count > 9 {
        "9+".into()
    } else {
        count.to_string()
    }
}

fn put(px: &mut [u8], w: u32, x: u32, y: u32, color: [u8; 4]) {
    let i = ((y * w + x) * 4) as usize;
    if let Some(slot) = px.get_mut(i..i + 4) {
        slot.copy_from_slice(&color);
    }
}

/// Returns `base` (RGBA, `w` x `h`) with a pill showing `count` in its bottom-right corner.
/// A count of 0 returns the icon unchanged.
pub fn with_badge(base: &[u8], w: u32, h: u32, count: u32) -> Vec<u8> {
    let mut px = base.to_vec();
    if count == 0 || w < 16 || h < 16 {
        return px;
    }
    let text = label(count);
    // Scale the font so the pill is about 40% of the icon's height.
    let scale = (h / 16).max(1);
    let glyphs = text.chars().count() as u32;
    let text_w = glyphs * GLYPH_W * scale + (glyphs - 1) * scale;
    let text_h = GLYPH_H * scale;
    let pad = scale + scale / 2 + 1;
    let (pill_w, pill_h) = (text_w + 2 * pad, text_h + 2 * pad);
    let (x0, y0) = (w - pill_w, h - pill_h);
    let r = pill_h / 2;
    // Rounded pill: a rectangle with half-circle ends.
    for y in 0..pill_h {
        for x in 0..pill_w {
            let dx = if x < r {
                r - x
            } else if x >= pill_w - r {
                x + 1 - (pill_w - r)
            } else {
                0
            };
            let dy = y.abs_diff(r);
            if dx * dx + dy * dy <= r * r + r {
                put(&mut px, w, x0 + x, y0 + y, FILL);
            }
        }
    }
    let mut gx = x0 + pad;
    for c in text.chars() {
        for (row, bits) in glyph(c).iter().enumerate() {
            for col in 0..GLYPH_W {
                if bits & (1 << (GLYPH_W - 1 - col)) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            put(
                                &mut px,
                                w,
                                gx + col * scale + sx,
                                y0 + pad + row as u32 * scale + sy,
                                INK,
                            );
                        }
                    }
                }
            }
        }
        gx += (GLYPH_W + 1) * scale;
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(w: u32, h: u32) -> Vec<u8> {
        vec![0; (w * h * 4) as usize]
    }
    fn at(px: &[u8], w: u32, x: u32, y: u32) -> &[u8] {
        let i = ((y * w + x) * 4) as usize;
        &px[i..i + 4]
    }

    #[test]
    fn zero_leaves_the_icon_alone() {
        let base = blank(32, 32);
        assert_eq!(with_badge(&base, 32, 32, 0), base);
    }

    #[test]
    fn a_count_paints_the_bottom_right_corner_only() {
        let base = blank(32, 32);
        let out = with_badge(&base, 32, 32, 3);
        assert_eq!(at(&out, 32, 0, 0), &[0, 0, 0, 0], "top-left untouched");
        assert_eq!(at(&out, 32, 32 - 1 - 6, 32 / 2 + 2).len(), 4);
        let painted = out.chunks(4).filter(|p| p[3] != 0).count();
        assert!(
            painted > 60 && painted < 400,
            "a small pill, got {painted} pixels"
        );
        assert!(out.chunks(4).any(|p| p == INK), "digits are drawn");
        assert!(out.chunks(4).any(|p| p == FILL), "pill is accent");
    }

    #[test]
    fn big_counts_say_nine_plus_and_draw_a_wider_pill() {
        assert_eq!(label(7), "7");
        assert_eq!(label(10), "9+");
        assert_eq!(label(4000), "9+");
        let one = with_badge(&blank(32, 32), 32, 32, 5);
        let many = with_badge(&blank(32, 32), 32, 32, 50);
        let count = |v: &[u8]| v.chunks(4).filter(|p| p[3] != 0).count();
        assert!(count(&many) > count(&one));
    }

    #[test]
    fn tiny_icons_are_returned_unchanged_instead_of_panicking() {
        let base = blank(8, 8);
        assert_eq!(with_badge(&base, 8, 8, 5), base);
    }

    #[test]
    fn every_glyph_fits_the_grid() {
        for c in "0123456789+".chars() {
            assert!(glyph(c).iter().all(|row| *row < 8), "{c}");
        }
    }
}
