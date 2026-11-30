//! Infinite sheet: a sparse grid of cells with arbitrary
//! (including negative) coordinates.

use std::collections::HashMap;

use crate::charset::{SliceCode, code_of_glyph, glyph_by_code};
use crate::color::Rgb;
use crate::export::json_unescape;

/// A cell position.
pub type Cell = (i64, i64);

/// Blank margins around the art on save (zero on every side by default).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Padding {
    pub left: i64,
    pub top: i64,
    pub right: i64,
    pub bottom: i64,
}

impl Padding {
    /// Side names for the settings dialog.
    pub const SIDES: [&str; 4] = ["left", "top", "right", "bottom"];

    pub fn side(&self, side: usize) -> i64 {
        match side {
            0 => self.left,
            1 => self.top,
            2 => self.right,
            _ => self.bottom,
        }
    }

    /// Mutable access by side index (0=left … 3=bottom).
    pub fn side_mut(&mut self, side: usize) -> &mut i64 {
        match side {
            0 => &mut self.left,
            1 => &mut self.top,
            2 => &mut self.right,
            _ => &mut self.bottom,
        }
    }
}

/// Occupied cell: slice code + optional color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellData {
    pub code: SliceCode,
    pub color: Option<Rgb>,
}

impl CellData {
    /// Cell without a color.
    pub const fn new(code: SliceCode) -> Self {
        Self { code, color: None }
    }
}

#[derive(Default)]
pub struct Sheet {
    cells: HashMap<Cell, CellData>,
}

impl Sheet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, cell: Cell) -> Option<CellData> {
        self.cells.get(&cell).copied()
    }

    pub fn set(&mut self, cell: Cell, data: CellData) {
        self.cells.insert(cell, data);
    }

    pub fn remove(&mut self, cell: Cell) {
        self.cells.remove(&cell);
    }

    /// Glyph of a cell (an empty cell is a space).
    pub fn glyph_at(&self, cell: Cell) -> char {
        match self.get(cell) {
            Some(data) => glyph_by_code(data.code.0, data.code.1, data.code.2),
            None => ' ',
        }
    }

    /// Content (min, max) bounds.
    pub fn bounds(&self) -> Option<(Cell, Cell)> {
        let &first = self.cells.keys().next()?;
        let (mut min_x, mut min_y) = first;
        let (mut max_x, mut max_y) = first;
        for &(x, y) in self.cells.keys() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        Some(((min_x, min_y), (max_x, max_y)))
    }

    /// Art size (width × height) by content bounds.
    pub fn size(&self) -> (i64, i64) {
        match self.bounds() {
            Some(((min_x, min_y), (max_x, max_y))) => (max_x - min_x + 1, max_y - min_y + 1),
            None => (0, 0),
        }
    }

    /// Size with padding added. An empty sheet does not grow.
    pub fn padded_size(&self, padding: &Padding) -> (i64, i64) {
        let (w, h) = self.size();
        if w == 0 && h == 0 {
            return (0, 0);
        }
        (
            w + padding.left.max(0) + padding.right.max(0),
            h + padding.top.max(0) + padding.bottom.max(0),
        )
    }

    /// Plain text: a strict rectangle (content bounds + padding), codes ->
    /// glyphs, no colors. Saving goes through `export`; kept for tests and
    /// as the simplest format.
    #[allow(dead_code)]
    pub fn to_text(&self, padding: &Padding) -> String {
        let Some(((min_x, min_y), (max_x, max_y))) = self.bounds() else {
            return String::new();
        };
        let (x0, x1) = (min_x - padding.left.max(0), max_x + padding.right.max(0));
        let (y0, y1) = (min_y - padding.top.max(0), max_y + padding.bottom.max(0));
        let mut out = String::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                out.push(self.glyph_at((x, y)));
            }
            out.push('\n');
        }
        out
    }

    /// Load a file with format auto-detection:
    /// - fastfetch export (a single JSON string with `\u001b`) is unwrapped
    ///   and parsed as ANSI;
    /// - ANSI text (has ESC codes) — glyphs + colors;
    /// - otherwise plain text (glyphs only, no colors).
    pub fn from_text(text: &str) -> Self {
        let trimmed = text.trim();
        if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.contains("\\u001b") {
            let inner = trimmed.trim_matches('"');
            return Self::from_text(&json_unescape(inner));
        }
        if text.contains('\x1b') {
            Self::from_ansi(text)
        } else {
            Self::from_plain(text)
        }
    }

    /// Plain text: glyphs only, unknown chars skipped.
    fn from_plain(text: &str) -> Self {
        let mut sheet = Sheet::new();
        for (row, line) in text.lines().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if let Some(code) = code_of_glyph(ch) {
                    sheet.set((col as i64, row as i64), CellData::new(code));
                }
            }
        }
        sheet
    }

    /// ANSI text (what `export::to_ansi` writes): SGR `\x1b[38;2;R;G;Bm`
    /// sets the color, `\x1b[39m` / `\x1b[0m` / `\x1b[m` resets it; other
    /// CSI sequences are skipped. Space is an empty cell.
    fn from_ansi(text: &str) -> Self {
        let mut sheet = Sheet::new();
        let mut color: Option<Rgb> = None;
        let mut col = 0i64;
        let mut row = 0i64;
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\n' => {
                    row += 1;
                    col = 0;
                }
                '\r' => {}
                '\x1b' => {
                    if chars.peek() == Some(&'[') {
                        chars.next();
                        // Params up to the final byte; only 'm' is interesting.
                        let mut params = String::new();
                        let mut final_byte = ' ';
                        while let Some(&c) = chars.peek() {
                            chars.next();
                            if c.is_ascii_alphabetic() {
                                final_byte = c;
                                break;
                            }
                            params.push(c);
                        }
                        if final_byte == 'm' {
                            match params.split(';').collect::<Vec<_>>().as_slice() {
                                [""] | ["0"] | ["39"] => color = None,
                                ["38", "2", r, g, b] => {
                                    if let (Ok(r), Ok(g), Ok(b)) = (r.parse(), g.parse(), b.parse())
                                    {
                                        color = Some(Rgb(r, g, b));
                                    }
                                }
                                _ => {} // other attributes are not interpreted
                            }
                        }
                    } else {
                        // Other escapes: consume the next char too.
                        chars.next();
                    }
                }
                ' ' => col += 1,
                c => {
                    if let Some(code) = code_of_glyph(c) {
                        sheet.set((col, row), CellData { code, color });
                    }
                    col += 1;
                }
            }
        }
        sheet
    }

    /// Colors used in the art, in first-seen order (top to bottom), with
    /// cell counts. Feeds the G palette.
    pub fn color_counts(&self) -> Vec<(Rgb, usize)> {
        let mut out: Vec<(Rgb, usize)> = Vec::new();
        let Some(((min_x, min_y), (max_x, max_y))) = self.bounds() else {
            return out;
        };
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if let Some(color) = self.cells.get(&(x, y)).and_then(|c| c.color) {
                    match out.iter_mut().find(|(c, _)| *c == color) {
                        Some((_, n)) => *n += 1,
                        None => out.push((color, 1)),
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{to_ansi, to_fastfetch};

    fn sheet_with(cells: &[(i64, i64, SliceCode)]) -> Sheet {
        let mut sheet = Sheet::new();
        for &(x, y, code) in cells {
            sheet.set((x, y), CellData::new(code));
        }
        sheet
    }

    /// Colored sheet — for export/load roundtrip tests.
    fn colored_sheet(cells: &[(i64, i64, SliceCode, Option<Rgb>)]) -> Sheet {
        let mut sheet = Sheet::new();
        for &(x, y, code, color) in cells {
            sheet.set((x, y), CellData { code, color });
        }
        sheet
    }

    /// Saving is a strict rectangle over the content bounds.
    #[test]
    fn to_text_is_full_rectangle() {
        let sheet = sheet_with(&[
            (-5, -3, (true, 2, 0)), // 🭁
            (2, -3, (true, 5, 0)),  // ▐
            (-5, 1, (true, 1, 4)),  // ◣
            (0, 1, (true, 2, 3)),   // 🭑
        ]);
        let pad = Padding::default();
        // Bounds: x ∈ [-5..2] (8 cols), y ∈ [-3..1] (5 rows).
        assert_eq!(
            sheet.to_text(&pad),
            "🭁      ▐\n        \n        \n        \n◣    🭑  \n"
        );
    }

    /// Padding adds empty rows and columns around the rectangle.
    #[test]
    fn to_text_with_padding() {
        let sheet = sheet_with(&[(0, 0, (true, 2, 0))]); // 🭁
        let pad = Padding {
            left: 1,
            top: 2,
            right: 1,
            bottom: 0,
        };
        assert_eq!(sheet.to_text(&pad), "   \n   \n 🭁 \n");
        assert_eq!(sheet.padded_size(&pad), (3, 3));
        assert_eq!(sheet.padded_size(&Padding::default()), (1, 1));
        // An empty sheet does not grow.
        assert_eq!(Sheet::new().padded_size(&pad), (0, 0));
    }

    #[test]
    fn to_text_empty() {
        assert_eq!(Sheet::new().to_text(&Padding::default()), "");
    }

    #[test]
    fn size_counts_content_rectangle() {
        let sheet = sheet_with(&[(0, 0, (true, 0, 0)), (9, 4, (true, 5, 5))]);
        assert_eq!(sheet.size(), (10, 5));
        assert_eq!(Sheet::new().size(), (0, 0));
    }

    /// A cell remembers its code: b-1-1 and b-0-0 render the same '█'
    /// but are different cells.
    #[test]
    fn cell_keeps_its_code() {
        let mut sheet = Sheet::new();
        sheet.set((0, 0), CellData::new((true, 1, 1)));
        sheet.set((1, 0), CellData::new((true, 0, 0)));
        assert_eq!(sheet.glyph_at((0, 0)), '█');
        assert_eq!(sheet.glyph_at((1, 0)), '█');
        assert_ne!(sheet.get((0, 0)), sheet.get((1, 0)));
    }

    /// Loading: multi-code glyph █ -> standard b-1-1, space — empty cell.
    #[test]
    fn from_text_uses_standard_code() {
        let sheet = Sheet::from_text("🭁 █\n\n◣");
        assert_eq!(sheet.get((0, 0)), Some(CellData::new((true, 2, 0))));
        assert_eq!(sheet.get((1, 0)), None);
        assert_eq!(sheet.get((2, 0)), Some(CellData::new((true, 1, 1))));
        assert_eq!(sheet.get((0, 2)), Some(CellData::new((true, 1, 4))));
        assert_eq!(sheet.get((5, 0)), None);
    }

    /// ANSI loading: colors are restored, escape codes do not break the grid.
    #[test]
    fn from_text_parses_ansi() {
        let sheet = Sheet::from_text(
            "\x1b[38;2;1;2;3m🭁\x1b[39m█\n\x1b[0m▐\r\n\x1b[1mAttributes do not reset colors",
        );
        assert_eq!(
            sheet.get((0, 0)),
            Some(CellData {
                code: (true, 2, 0),
                color: Some(Rgb(1, 2, 3))
            })
        );
        assert_eq!(sheet.get((1, 0)), Some(CellData::new((true, 1, 1))));
        assert_eq!(sheet.get((0, 1)), Some(CellData::new((true, 5, 0))));
        // ESC[1m — unknown attribute: color is kept; 'A' is not a glyph.
        assert_eq!(sheet.get((0, 2)), None);
    }

    /// ANSI roundtrip: to_ansi -> from_text returns the same cells.
    #[test]
    fn ansi_roundtrip() {
        let original = colored_sheet(&[
            (0, 0, (true, 2, 0), Some(Rgb(1, 2, 3))),
            (1, 0, (true, 1, 1), None),
            (0, 1, (true, 1, 4), Some(Rgb(9, 8, 7))),
        ]);
        let reloaded = Sheet::from_text(&to_ansi(&original, &Padding::default()));
        for x in 0..2i64 {
            for y in 0..2i64 {
                assert_eq!(reloaded.get((x, y)), original.get((x, y)), "x{x} y{y}");
            }
        }
    }

    /// Fastfetch roundtrip: the single-line JSON unwraps into ANSI.
    #[test]
    fn fastfetch_roundtrip() {
        let original = colored_sheet(&[
            (0, 0, (true, 2, 0), Some(Rgb(1, 2, 3))),
            (1, 0, (true, 1, 1), Some(Rgb(9, 8, 7))),
        ]);
        let reloaded = Sheet::from_text(&to_fastfetch(&original, &Padding::default()));
        assert_eq!(reloaded.get((0, 0)), original.get((0, 0)));
        assert_eq!(reloaded.get((1, 0)), original.get((1, 0)));
    }

    /// Palette: colors in first-seen order, with cell counts.
    #[test]
    fn color_counts_first_seen() {
        let sheet = colored_sheet(&[
            (0, 0, (true, 2, 0), Some(Rgb(1, 1, 1))),
            (1, 0, (true, 1, 1), None),
            (2, 0, (true, 0, 0), Some(Rgb(2, 2, 2))),
            (0, 1, (true, 1, 4), Some(Rgb(1, 1, 1))),
        ]);
        assert_eq!(
            sheet.color_counts(),
            vec![(Rgb(1, 1, 1), 2), (Rgb(2, 2, 2), 1)]
        );
        assert!(Sheet::new().color_counts().is_empty());
    }

    /// Text without mapped glyphs -> empty sheet.
    #[test]
    fn from_text_skips_unknown() {
        assert_eq!(Sheet::from_text("hello\nworld").size(), (0, 0));
    }
}
