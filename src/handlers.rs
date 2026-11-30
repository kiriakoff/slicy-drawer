//! User handlers — all art-modification logic lives here.
//!
//! Two handler types:
//!
//! 1. [`CellFn`] — modifies the cell under the cursor. Input: `Option<CellData>`
//!    (`None` — empty cell) and [`Ctx`], a snapshot of editor state.
//!    Output: new content; `None` erases the cell.
//! 2. [`SheetFn`] — modifies the whole sheet at once. Unused so far —
//!    reserved for global operations.
//!
//! Main logic — "slices" (Q/Z/E/C/S): the code is modified directly
//! (slices wrap: 0 - 1 = 5, 5 + 1 = 0; S flips the baseline) and the cell
//! updates only if a glyph exists for the new code ([`find_glyph`]).
//! An empty cell equals [`DEFAULT_CODE`] (`u-1-1`).
//! Color: G opens the form, F paints the glyph ([`apply_color`]).

use ratatui::crossterm::event::KeyCode;

use crate::charset::{DEFAULT_CODE, SliceCode, find_glyph};
use crate::color::Rgb;
use crate::sheet::{Cell, CellData, Sheet};

/// Type 1: cell under the cursor -> new content (`None` — erase).
pub type CellFn = fn(Option<CellData>, &Ctx) -> Option<CellData>;

/// Type 2: the whole sheet + cursor position.
pub type SheetFn = fn(&mut Sheet, Cell, &Ctx);

/// A handler of either type.
#[derive(Clone, Copy)]
pub enum Handler {
    Cell(CellFn),
    /// Reserved for global operations (fill, clear).
    #[allow(dead_code)]
    Sheet(SheetFn),
}

/// Snapshot of editor state passed to handlers. The sheet is not here:
/// type-2 handlers receive it separately as `&mut`.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    /// Current color (picked via the G form).
    pub color: Rgb,
}

/// Change the cell's code (color is kept). If no glyph exists for the new
/// code, the cell is left unchanged.
fn modify(cell: Option<CellData>, f: impl FnOnce(SliceCode) -> SliceCode) -> Option<CellData> {
    let (b, l, r) = f(cell.unwrap_or_else(|| CellData::new(DEFAULT_CODE)).code);
    match find_glyph(b, l, r) {
        // Glyph found — update the code; not found — keep the cell as is.
        Some(_) => Some(CellData {
            code: (b, l, r),
            color: cell.and_then(|c| c.color),
        }),
        None => cell,
    }
}

// ---------- Main logic: slices ----------

/// Q: left slice -1 (wraps: 0 -> 5).
pub fn slice_left_dec(cell: Option<CellData>, _ctx: &Ctx) -> Option<CellData> {
    modify(cell, |(b, l, r)| (b, (l + 5) % 6, r))
}

/// Z: left slice +1 (wraps: 5 -> 0).
pub fn slice_left_inc(cell: Option<CellData>, _ctx: &Ctx) -> Option<CellData> {
    modify(cell, |(b, l, r)| (b, (l + 1) % 6, r))
}

/// E: right slice -1 (wraps: 0 -> 5).
pub fn slice_right_dec(cell: Option<CellData>, _ctx: &Ctx) -> Option<CellData> {
    modify(cell, |(b, l, r)| (b, l, (r + 5) % 6))
}

/// C: right slice +1 (wraps: 5 -> 0).
pub fn slice_right_inc(cell: Option<CellData>, _ctx: &Ctx) -> Option<CellData> {
    modify(cell, |(b, l, r)| (b, l, (r + 1) % 6))
}

/// S: flip the baseline (b <-> u).
pub fn invert_baseline(cell: Option<CellData>, _ctx: &Ctx) -> Option<CellData> {
    modify(cell, |(b, l, r)| (!b, l, r))
}

/// R: reset the glyph under the cursor — the cell becomes empty.
pub fn reset_glyph(_cell: Option<CellData>, _ctx: &Ctx) -> Option<CellData> {
    None
}

// ---------- Color ----------

/// F: paint the glyph under the cursor with the current color.
/// Empty cells stay empty.
pub fn apply_color(cell: Option<CellData>, ctx: &Ctx) -> Option<CellData> {
    cell.map(|c| CellData {
        color: Some(ctx.color),
        ..c
    })
}

/// Key -> handler bindings. Latin keys plus the Russian-layout keys on the
/// same positions (й/я/у/с/ы/к/а); Shift variants are normalized.
pub fn default_bindings() -> Vec<(KeyCode, Handler)> {
    use Handler::Cell;
    vec![
        (KeyCode::Char('q'), Cell(slice_left_dec)),
        (KeyCode::Char('й'), Cell(slice_left_dec)),
        (KeyCode::Char('z'), Cell(slice_left_inc)),
        (KeyCode::Char('я'), Cell(slice_left_inc)),
        (KeyCode::Char('e'), Cell(slice_right_dec)),
        (KeyCode::Char('у'), Cell(slice_right_dec)),
        (KeyCode::Char('c'), Cell(slice_right_inc)),
        (KeyCode::Char('с'), Cell(slice_right_inc)),
        (KeyCode::Char('s'), Cell(invert_baseline)),
        (KeyCode::Char('ы'), Cell(invert_baseline)),
        (KeyCode::Char('r'), Cell(reset_glyph)),
        (KeyCode::Char('к'), Cell(reset_glyph)),
        (KeyCode::Char('f'), Cell(apply_color)),
        (KeyCode::Char('а'), Cell(apply_color)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charset::glyph_by_code;

    fn cell(code: SliceCode) -> Option<CellData> {
        Some(CellData::new(code))
    }

    fn ctx(color: Rgb) -> Ctx {
        Ctx { color }
    }

    /// S on an empty cell (u-1-1) yields exactly b-1-1, and back.
    #[test]
    fn invert_default_code() {
        let ctx = ctx(Rgb::WHITE);
        assert_eq!(invert_baseline(None, &ctx), cell((true, 1, 1)));
        assert_eq!(
            invert_baseline(cell((false, 1, 1)), &ctx),
            cell((true, 1, 1))
        );
        assert_eq!(
            invert_baseline(cell((true, 1, 1)), &ctx),
            cell((false, 1, 1))
        );
    }

    /// Slices wrap (0 - 1 = 5, 5 + 1 = 0) and keep the cell color.
    #[test]
    fn slices_are_cyclic_and_keep_color() {
        let ctx = ctx(Rgb::WHITE);
        // Z from u-1-1: 1 -> 2 -> 3 -> 4 -> 5 -> 0 -> 1
        let mut cur = cell((false, 1, 1));
        for expected_l in [2, 3, 4, 5, 0, 1] {
            cur = slice_left_inc(cur, &ctx);
            assert_eq!(cur, cell((false, expected_l, 1)));
        }
        // Q from u-1-1: 1 -> 0 -> 5 -> 4
        let mut cur = cell((false, 1, 1));
        for expected_l in [0, 5, 4] {
            cur = slice_left_dec(cur, &ctx);
            assert_eq!(cur, cell((false, expected_l, 1)));
        }
        // C/E on the right slice: 5 + 1 = 0, 0 - 1 = 5.
        assert_eq!(
            slice_right_inc(cell((true, 4, 5)), &ctx),
            cell((true, 4, 0))
        );
        assert_eq!(
            slice_right_dec(cell((true, 4, 0)), &ctx),
            cell((true, 4, 5))
        );
        // Color survives code modification.
        let colored = CellData {
            code: (false, 1, 1),
            color: Some(Rgb(7, 7, 7)),
        };
        assert_eq!(
            slice_left_inc(Some(colored), &ctx),
            Some(CellData {
                code: (false, 2, 1),
                color: Some(Rgb(7, 7, 7))
            })
        );
    }

    /// F paints only existing cells; the code is untouched.
    #[test]
    fn apply_color_paints_existing_cell_only() {
        let ctx = ctx(Rgb(1, 2, 3));
        assert_eq!(apply_color(None, &ctx), None);
        assert_eq!(
            apply_color(cell((true, 1, 1)), &ctx),
            Some(CellData {
                code: (true, 1, 1),
                color: Some(Rgb(1, 2, 3))
            })
        );
        // Repaint: the old color is replaced.
        assert_eq!(
            apply_color(
                Some(CellData {
                    code: (true, 0, 0),
                    color: Some(Rgb(9, 9, 9))
                }),
                &ctx
            ),
            Some(CellData {
                code: (true, 0, 0),
                color: Some(Rgb(1, 2, 3))
            })
        );
    }

    /// R erases the cell (also a no-op on an empty one).
    #[test]
    fn reset_glyph_erases_cell() {
        let ctx = ctx(Rgb::WHITE);
        assert_eq!(reset_glyph(cell((true, 1, 1)), &ctx), None);
        assert_eq!(reset_glyph(None, &ctx), None);
    }

    /// b-1-1 renders as the full block '█' (as promised for S).
    #[test]
    fn b11_is_full_block() {
        assert_eq!(glyph_by_code(true, 1, 1), '█');
        assert_eq!(glyph_by_code(false, 1, 1), ' ');
    }
}
