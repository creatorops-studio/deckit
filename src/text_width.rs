//! Helvetica (standard 14 font) glyph widths in units of 1/1000 em.
//!
//! Values are the canonical Adobe Helvetica AFM widths for printable ASCII.
//! Used only to *estimate* rendered text width for the layout debugger
//! (text-overflow check). Non-ASCII characters fall back to 600 units.

/// Width of one character in 1/1000 em, or `None` if not in the table.
pub fn helvetica_width(ch: char) -> Option<u32> {
    Some(match ch {
        ' ' => 278,
        '!' => 278,
        '"' => 355,
        '#' => 556,
        '$' => 556,
        '%' => 889,
        '&' => 667,
        '\'' => 191,
        '(' => 333,
        ')' => 333,
        '*' => 389,
        '+' => 584,
        ',' => 278,
        '-' => 333,
        '.' => 278,
        '/' => 278,
        '0'..='9' => 556,
        ':' => 278,
        ';' => 278,
        '<' => 584,
        '=' => 584,
        '>' => 584,
        '?' => 556,
        '@' => 1015,
        'A' => 667,
        'B' => 667,
        'C' => 722,
        'D' => 722,
        'E' => 667,
        'F' => 611,
        'G' => 778,
        'H' => 722,
        'I' => 278,
        'J' => 500,
        'K' => 667,
        'L' => 556,
        'M' => 833,
        'N' => 722,
        'O' => 778,
        'P' => 667,
        'Q' => 778,
        'R' => 722,
        'S' => 667,
        'T' => 611,
        'U' => 722,
        'V' => 667,
        'W' => 944,
        'X' => 667,
        'Y' => 667,
        'Z' => 611,
        '[' => 278,
        '\\' => 278,
        ']' => 278,
        '^' => 469,
        '_' => 556,
        '`' => 333,
        'a' => 556,
        'b' => 556,
        'c' => 500,
        'd' => 556,
        'e' => 556,
        'f' => 278,
        'g' => 556,
        'h' => 556,
        'i' => 222,
        'j' => 222,
        'k' => 500,
        'l' => 222,
        'm' => 833,
        'n' => 556,
        'o' => 556,
        'p' => 556,
        'q' => 556,
        'r' => 333,
        's' => 500,
        't' => 278,
        'u' => 556,
        'v' => 500,
        'w' => 722,
        'x' => 500,
        'y' => 500,
        'z' => 500,
        '{' => 334,
        '|' => 260,
        '}' => 334,
        '~' => 584,
        _ => return None,
    })
}

/// Estimated rendered width of `text` in points at `font_size` points.
/// Accumulated in u64: a ~4.3M-character value would overflow a u32 sum
/// (wrapping in release, panicking in debug) and understate the width
/// (audit run-1 hardening note).
pub fn text_width_pt(text: &str, font_size: f32) -> f32 {
    let units: u64 = text
        .chars()
        .map(|c| helvetica_width(c).unwrap_or(600) as u64)
        .sum();
    units as f32 / 1000.0 * font_size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_are_sane() {
        // "Alice Example" at 11pt must be well under 250pt wide.
        let w = text_width_pt("Alice Example", 11.0);
        assert!(w > 50.0 && w < 200.0, "width={w}");
        // 'W' is the widest ASCII letter.
        assert_eq!(helvetica_width('W'), Some(944));
        assert_eq!(helvetica_width('i'), Some(222));
    }
}
