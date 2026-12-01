//! The palette shared by the PDF, DOCX and HTML exports.

/// Body text.
pub(crate) const INK: &str = "#1D1A16";
/// Subtitles, small print, quotes, completed tasks.
pub(crate) const SECONDARY: &str = "#5E554B";
/// Hairline rules and borders.
pub(crate) const RULE: &str = "#D8CCB6";
/// The header note and links.
pub(crate) const OXBLOOD: &str = "#8B2A22";
/// Background of code blocks.
pub(crate) const SHADE: &str = "#F6F1E7";

/// `#RRGGBB` → `[r, g, b]`, at compile time.
pub(crate) const fn rgb(hex: &str) -> [u8; 3] {
    const fn nibble(b: u8) -> u8 {
        match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => panic!("not a hex colour"),
        }
    }
    let b = hex.as_bytes();
    assert!(b.len() == 7 && b[0] == b'#');
    [nibble(b[1]) << 4 | nibble(b[2]), nibble(b[3]) << 4 | nibble(b[4]), nibble(b[5]) << 4 | nibble(b[6])]
}

/// `#RRGGBB` → `RRGGBB` (the form OOXML wants).
pub(crate) fn bare(hex: &str) -> &str {
    hex.trim_start_matches('#')
}
