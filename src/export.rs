//! Sheet export: ANSI text and a JSON string for fastfetch configs.

use crate::color::Rgb;
use crate::sheet::{Padding, Sheet};

/// ANSI text: glyphs in 24-bit color (`ESC[38;2;R;G;Bm`), back to the
/// terminal default with `ESC[39m`. The output is a strict rectangle:
/// content bounds expanded by the padding on every side.
pub fn to_ansi(sheet: &Sheet, padding: &Padding) -> String {
    let Some(((min_x, min_y), (max_x, max_y))) = sheet.bounds() else {
        return String::new();
    };
    let (x0, x1) = (min_x - padding.left.max(0), max_x + padding.right.max(0));
    let (y0, y1) = (min_y - padding.top.max(0), max_y + padding.bottom.max(0));

    let mut out = String::new();
    let mut current: Option<Rgb> = None;
    for y in y0..=y1 {
        for x in x0..=x1 {
            // Switch the SGR code only when the color changes.
            let color = sheet.get((x, y)).and_then(|c| c.color);
            if color != current {
                out.push_str(&sgr_fg(color));
                current = color;
            }
            out.push(sheet.glyph_at((x, y)));
        }
        out.push('\n');
    }
    out
}

/// SGR sequence for a text color; `None` — terminal default.
fn sgr_fg(color: Option<Rgb>) -> String {
    match color {
        Some(Rgb(r, g, b)) => format!("\x1b[38;2;{r};{g};{b}m"),
        None => "\x1b[39m".to_string(),
    }
}

/// JSON string for a fastfetch config (logo type `data-raw`):
///
/// ```jsonc
/// "logo": { "type": "data-raw", "source": "<what this function returns>" }
/// ```
///
/// The whole picture as one json-value on a single line: ESC codes escaped
/// as `\u001b`, newlines as `\n`; the trailing `\n` is dropped.
pub fn to_fastfetch(sheet: &Sheet, padding: &Padding) -> String {
    let ansi = to_ansi(sheet, padding);
    let trimmed = ansi.trim_end_matches('\n');
    json_string(trimmed)
}

/// Escape text into a JSON string literal (with quotes).
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Expand JSON string content (no quotes): `\n` `\r` `\t` `\"` `\\` `\uXXXX`.
/// Unknown escapes just drop the backslash. Counterpart of [`json_string`];
/// used when loading the fastfetch format.
pub fn json_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(c) => out.push(c),
                    // Malformed \u — keep as is.
                    None => {
                        out.push_str("\\u");
                        out.push_str(&hex);
                    }
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charset::SliceCode;
    use crate::sheet::CellData;

    fn sheet_with(cells: &[(i64, i64, SliceCode, Option<Rgb>)]) -> Sheet {
        let mut sheet = Sheet::new();
        for &(x, y, code, color) in cells {
            sheet.set((x, y), CellData { code, color });
        }
        sheet
    }

    /// A sheet without colors exports as plain text — same as to_text.
    #[test]
    fn ansi_without_colors_is_plain() {
        let sheet = sheet_with(&[
            (-5, -3, (true, 2, 0), None), // 🭁
            (2, -3, (true, 5, 0), None),  // ▐
            (-5, 1, (true, 1, 4), None),  // ◣
            (0, 1, (true, 2, 3), None),   // 🭑
        ]);
        let pad = Padding::default();
        assert_eq!(to_ansi(&sheet, &pad), sheet.to_text(&pad));
    }

    /// Colored cells get truecolor codes, back to default is ESC[39m.
    /// The rectangle keeps trailing spaces (no ragged trimming).
    #[test]
    fn ansi_colors_and_rectangle() {
        let sheet = sheet_with(&[
            (0, 0, (true, 1, 1), Some(Rgb(255, 0, 0))),  // █ red
            (1, 0, (false, 1, 1), Some(Rgb(0, 255, 0))), // ' ' green
            (2, 0, (true, 0, 0), None),                  // █ uncolored
            (5, 0, (false, 1, 1), None),                 // empty row tail
        ]);
        assert_eq!(
            to_ansi(&sheet, &Padding::default()),
            "\x1b[38;2;255;0;0m█\x1b[38;2;0;255;0m \x1b[39m█   \n"
        );
    }

    /// Padding expands the rectangle with empty rows and columns.
    #[test]
    fn padding_expands_rectangle() {
        let sheet = sheet_with(&[(0, 0, (true, 2, 0), None)]); // 🭁
        let pad = Padding {
            left: 1,
            top: 2,
            right: 1,
            bottom: 0,
        };
        assert_eq!(to_ansi(&sheet, &pad), "   \n   \n 🭁 \n");
        // Padded size: 1+1+1 × 1+2+0
        assert_eq!(sheet.padded_size(&pad), (3, 3));
        assert_eq!(sheet.padded_size(&Padding::default()), (1, 1));
    }

    /// Fastfetch: single-line JSON string with ESC and \n escaped.
    #[test]
    fn fastfetch_is_single_line_json() {
        let sheet = sheet_with(&[
            (-1, -1, (true, 2, 0), None), // 🭁 — second line, for \n
            (0, 0, (true, 1, 1), Some(Rgb(255, 0, 0))),
            (1, 0, (true, 0, 0), None),
        ]);
        let out = to_fastfetch(&sheet, &Padding::default());
        assert!(out.starts_with('"') && out.ends_with('"'));
        // No raw newlines or ESC inside.
        assert!(!out.contains('\n'));
        assert!(!out.contains('\u{1b}'));
        assert!(out.contains("\\u001b[38;2;255;0;0m"));
        assert!(out.contains("\\u001b[39m"));
        assert!(out.contains("\\n"));
        // The data matches the ANSI export.
        let unescaped = out
            .trim_start_matches('"')
            .trim_end_matches('"')
            .replace("\\u001b", "\u{1b}")
            .replace("\\n", "\n");
        assert_eq!(
            unescaped,
            to_ansi(&sheet, &Padding::default()).trim_end_matches('\n')
        );
    }

    /// JSON escaping of quotes, slashes and control chars.
    #[test]
    fn json_string_escapes() {
        assert_eq!(json_string("a\"b\\c\nd\te"), "\"a\\\"b\\\\c\\nd\\te\"");
        assert_eq!(json_string("\u{1}"), "\"\\u0001\"");
        assert_eq!(json_string("🭁"), "\"🭁\""); // unicode is not escaped
    }

    /// Unescaping is the inverse of json_string.
    #[test]
    fn json_unescape_roundtrip() {
        let source = "\u{1b}[38;2;1;2;3m█\u{1b}[39m\n🭁 \\";
        let escaped = json_string(source);
        assert_eq!(json_unescape(escaped.trim_matches('"')), source);
        assert_eq!(json_unescape("\\\"x"), "\"x");
        assert_eq!(json_unescape("\\uZZZZ"), "\\uZZZZ");
    }
}
