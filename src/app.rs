//! Editor state and key handling.

use std::fs;

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use crate::color::Rgb;
use crate::export::{to_ansi, to_fastfetch};
use crate::handlers::{Ctx, Handler, default_bindings};
use crate::input::TextField;
use crate::sheet::{Cell, Padding, Sheet};

/// Minimum distance from the cursor to the viewport edges.
const MARGIN_X: i64 = 10;
const MARGIN_Y: i64 = 5;

/// Esc menu entries; focus moves with arrows.
pub const MENU_ITEMS: [&str; 4] = ["Сохранить", "Загрузить", "Выход без сохранения", "Отмена"];

/// Save-format dialog entries.
pub const FORMAT_ITEMS: [&str; 2] = ["ANSI — цветной текст", "Fastfetch — JSON для конфига"];

/// Help card lines (`?`) — the only place bindings are described.
pub const HELP_ITEMS: [(&str, &str); 12] = [
    ("←↑↓→", "курсор"),
    ("Shift+←↑↓→", "прыжок на треть экрана"),
    ("Q / Z", "левый срез −1 / +1"),
    ("E / C", "правый срез −1 / +1"),
    ("S", "инвертировать базовую линию"),
    ("R", "сброс глифа под курсором"),
    ("G", "цвет: свой RGB + палитра арта"),
    ("F", "покрасить символ под курсором"),
    ("P", "паддинг пустых полей при сохранении"),
    ("Esc", "меню: сохранить / загрузить / выход"),
    ("?", "показать/скрыть эту справку"),
    ("Ctrl+C / Ctrl+Q", "выход без сохранения"),
];

/// Save format.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SaveFormat {
    /// ANSI text with colors.
    Ansi,
    /// JSON string (`data-raw`) for a fastfetch config.
    Fastfetch,
}

impl SaveFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ansi => "ANSI",
            Self::Fastfetch => "Fastfetch",
        }
    }
}

/// What the filename input is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Purpose {
    Save,
    Load,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Canvas editing.
    Editing,
    /// Esc menu; `focus` indexes `MENU_ITEMS`.
    Menu { focus: usize },
    /// Filename input (save or load).
    InputName { purpose: Purpose },
    /// Save-format picker (after the name).
    ChooseFormat { focus: usize },
    /// Padding editor (P): side + draft values.
    PadEdit { side: usize, draft: Padding },
    /// RGB color form (G).
    InputColor,
    /// Bindings card (`?`).
    Help,
}

pub struct App {
    pub sheet: Sheet,
    /// Cursor position on the sheet.
    pub cursor: Cell,
    /// Top-left corner of the viewport (camera).
    pub offset: Cell,
    /// Canvas inner size (updated on draw).
    pub sheet_size: (u16, u16),
    /// Camera waits for centering (start, open, load).
    pub needs_center: bool,

    /// Current color: applied by F, picked via G.
    pub color: Rgb,
    /// Blank margins around the art on save (set via P).
    pub padding: Padding,
    /// Color form input (validated live on draw).
    pub color_input: TextField,
    /// Selected palette entry and its scroll window.
    pub color_pick: usize,
    pub color_scroll: usize,

    pub mode: Mode,
    pub file_name: String,
    /// Filename input.
    pub name_input: TextField,
    /// Path awaiting the format choice.
    pub save_path: String,
    /// Status message (right side of the status bar).
    pub message: Option<String>,
    /// Key -> handler bindings (see the `handlers` module).
    pub bindings: Vec<(KeyCode, Handler)>,
    pub should_quit: bool,
}

impl App {
    pub fn new() -> Self {
        let sheet_size = (80u16, 24u16);
        Self {
            sheet: Sheet::new(),
            cursor: (0, 0),
            offset: (-(sheet_size.0 as i64 / 2), -(sheet_size.1 as i64 / 2)),
            sheet_size,
            needs_center: true,
            color: Rgb::WHITE,
            padding: Padding::default(),
            color_input: TextField::new(),
            color_pick: 0,
            color_scroll: 0,
            mode: Mode::Editing,
            file_name: String::new(),
            name_input: TextField::new(),
            save_path: String::new(),
            message: None,
            bindings: default_bindings(),
            should_quit: false,
        }
    }

    /// Open a file from the first CLI arg (`slicy-drawer file.txt`).
    /// A missing file is not an error: the sheet stays empty, the name is
    /// kept for saving, the reason lands in the status bar.
    pub fn open(mut self, path: Option<&str>) -> Self {
        let Some(path) = path else {
            return self;
        };
        match fs::read_to_string(path) {
            Ok(text) => {
                self.sheet = Sheet::from_text(&text);
                self.file_name = path.to_string();
            }
            Err(e) => {
                self.file_name = path.to_string();
                self.message = Some(format!("Не открылся ({e}), начинаю пустым: {path}"));
            }
        }
        // Fresh sheet — padding back to zeros.
        self.padding = Padding::default();
        self.needs_center = true;
        self
    }

    pub fn on_key(&mut self, code: KeyCode, mods: KeyModifiers) {
        match self.mode {
            Mode::Editing => self.on_key_editing(code, mods),
            Mode::Menu { focus } => self.on_key_menu(code, focus),
            Mode::InputName { purpose } => self.on_key_input(code, purpose),
            Mode::ChooseFormat { focus } => self.on_key_format(code, focus),
            Mode::PadEdit { side, draft } => self.on_key_pad(code, side, draft),
            Mode::InputColor => self.on_key_color_input(code),
            Mode::Help => self.on_key_help(code),
        }
    }

    fn on_key_editing(&mut self, code: KeyCode, mods: KeyModifiers) {
        // Quit without saving.
        if code == KeyCode::Char('c') && mods.contains(KeyModifiers::CONTROL) {
            self.should_quit = true;
            return;
        }
        if code == KeyCode::Char('q') && mods.contains(KeyModifiers::CONTROL) {
            self.should_quit = true;
            return;
        }
        self.message = None;

        // Shift+arrow: jump by a third of the screen.
        let big = mods.contains(KeyModifiers::SHIFT);
        let step_x = ((self.sheet_size.0.max(1) as i64) / 3).max(1);
        let step_y = ((self.sheet_size.1.max(1) as i64) / 3).max(1);
        let one = |big: bool, step: i64| if big { step } else { 1 };

        match code {
            KeyCode::Left => self.move_cursor(-one(big, step_x), 0),
            KeyCode::Right => self.move_cursor(one(big, step_x), 0),
            KeyCode::Up => self.move_cursor(0, -one(big, step_y)),
            KeyCode::Down => self.move_cursor(0, one(big, step_y)),

            // G: color form — custom RGB + palette of used colors.
            KeyCode::Char('g') | KeyCode::Char('G' | 'п' | 'П') => {
                self.color_input.clear();
                self.color_pick = 0;
                self.color_scroll = 0;
                self.mode = Mode::InputColor;
            }

            // P: save padding editor.
            KeyCode::Char('p') | KeyCode::Char('P' | 'з' | 'З') => {
                self.mode = Mode::PadEdit {
                    side: 0,
                    draft: self.padding,
                };
            }

            // ?: the bindings card.
            KeyCode::Char('?') | KeyCode::Char('/') => self.mode = Mode::Help,

            KeyCode::Esc => self.mode = Mode::Menu { focus: 0 },
            _ => {}
        }

        // User handlers: a key from the bindings table. Ctrl/Alt never
        // trigger them; Shift+letter means the same letter.
        if mods.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return;
        }
        let bind_key = match code {
            KeyCode::Char(c) if c.is_uppercase() => {
                KeyCode::Char(c.to_lowercase().next().unwrap_or(c))
            }
            other => other,
        };
        if let Some(&(_, handler)) = self.bindings.iter().find(|(key, _)| *key == bind_key) {
            self.apply_handler(handler);
        }
    }

    fn on_key_menu(&mut self, code: KeyCode, mut focus: usize) {
        let last = MENU_ITEMS.len() - 1;
        match code {
            KeyCode::Up | KeyCode::Left => focus = (focus + last) % MENU_ITEMS.len(),
            KeyCode::Down | KeyCode::Right => focus = (focus + 1) % MENU_ITEMS.len(),
            KeyCode::Enter => {
                match focus {
                    0 => {
                        self.name_input.set(&self.file_name);
                        self.mode = Mode::InputName {
                            purpose: Purpose::Save,
                        };
                    }
                    1 => {
                        self.name_input.set(&self.file_name);
                        self.mode = Mode::InputName {
                            purpose: Purpose::Load,
                        };
                    }
                    2 => self.should_quit = true,
                    _ => self.mode = Mode::Editing,
                }
                return;
            }
            KeyCode::Esc => {
                self.mode = Mode::Editing;
                return;
            }
            _ => {}
        }
        self.mode = Mode::Menu { focus };
    }

    fn on_key_input(&mut self, code: KeyCode, purpose: Purpose) {
        match code {
            KeyCode::Enter => {
                let name = self.name_input.value().trim().to_string();
                if name.is_empty() {
                    self.message = Some("Имя файла не может быть пустым".into());
                    return;
                }
                match purpose {
                    Purpose::Save => {
                        // Name remembered — the format is asked next.
                        self.save_path = name;
                        self.mode = Mode::ChooseFormat { focus: 0 };
                    }
                    Purpose::Load => match fs::read_to_string(&name) {
                        Ok(text) => {
                            self.sheet = Sheet::from_text(&text);
                            self.file_name = name.clone();
                            self.message = Some(format!("Загружено: {name}"));
                            self.padding = Padding::default();
                            self.needs_center = true;
                            self.mode = Mode::Editing;
                        }
                        Err(e) => self.message = Some(format!("Ошибка чтения: {e}")),
                    },
                }
            }
            KeyCode::Esc => self.mode = Mode::Editing,
            KeyCode::Left => self.name_input.left(),
            KeyCode::Right => self.name_input.right(),
            KeyCode::Home => self.name_input.home(),
            KeyCode::End => self.name_input.end(),
            KeyCode::Backspace => self.name_input.backspace(),
            KeyCode::Delete => self.name_input.delete(),
            KeyCode::Char(c) if !c.is_control() => self.name_input.insert(c),
            _ => {}
        }
    }

    /// Format dialog: Enter saves with the picked format, Esc returns
    /// to the filename input.
    fn on_key_format(&mut self, code: KeyCode, mut focus: usize) {
        let last = FORMAT_ITEMS.len() - 1;
        match code {
            KeyCode::Up | KeyCode::Left => focus = (focus + last) % FORMAT_ITEMS.len(),
            KeyCode::Down | KeyCode::Right => focus = (focus + 1) % FORMAT_ITEMS.len(),
            KeyCode::Enter => {
                let format = match focus {
                    0 => SaveFormat::Ansi,
                    _ => SaveFormat::Fastfetch,
                };
                let path = std::mem::take(&mut self.save_path);
                self.do_save(path, format);
                return;
            }
            KeyCode::Esc => {
                self.mode = Mode::InputName {
                    purpose: Purpose::Save,
                };
                return;
            }
            _ => {}
        }
        self.mode = Mode::ChooseFormat { focus };
    }

    /// Write the file in the chosen format and return to editing.
    fn do_save(&mut self, path: String, format: SaveFormat) {
        self.file_name = path.clone();
        let content = match format {
            SaveFormat::Ansi => to_ansi(&self.sheet, &self.padding),
            SaveFormat::Fastfetch => to_fastfetch(&self.sheet, &self.padding),
        };
        match fs::write(&path, content) {
            Ok(()) => {
                self.message = Some(format!("Сохранено ({}): {}", format.label(), path));
                self.mode = Mode::Editing;
            }
            Err(e) => self.message = Some(format!("Ошибка записи: {e}")),
        }
    }

    /// Color form: Up/Down — used-colors palette, arrows/typing edit the
    /// value, Enter applies (validated live in ui).
    fn on_key_color_input(&mut self, code: KeyCode) {
        let palette_len = self.sheet.color_counts().len();
        match code {
            KeyCode::Up if palette_len > 0 => {
                self.color_pick = (self.color_pick + palette_len - 1) % palette_len;
                self.sync_color_input();
            }
            KeyCode::Down if palette_len > 0 => {
                self.color_pick = (self.color_pick + 1) % palette_len;
                self.sync_color_input();
            }
            KeyCode::Left => self.color_input.left(),
            KeyCode::Right => self.color_input.right(),
            KeyCode::Home => self.color_input.home(),
            KeyCode::End => self.color_input.end(),
            KeyCode::Backspace => self.color_input.backspace(),
            KeyCode::Delete => self.color_input.delete(),
            KeyCode::Enter => match Rgb::parse(self.color_input.value().trim()) {
                Some(rgb) => {
                    self.color = rgb;
                    self.message = Some(format!("Цвет: {}", rgb.hex()));
                    self.mode = Mode::Editing;
                }
                None => {
                    self.message = Some("Не похоже на RGB: попробуй 255,128,0 или #ff8000".into());
                }
            },
            KeyCode::Esc => self.mode = Mode::Editing,
            KeyCode::Char(c) if !c.is_control() => self.color_input.insert(c),
            _ => {}
        }
    }

    /// Padding dialog: Up/Down — side, Left/Right — value (never below zero),
    /// Enter applies, Esc cancels.
    fn on_key_pad(&mut self, code: KeyCode, mut side: usize, mut draft: Padding) {
        match code {
            KeyCode::Up => side = (side + 3) % 4,
            KeyCode::Down => side = (side + 1) % 4,
            KeyCode::Left => {
                let v = draft.side_mut(side);
                *v = (*v - 1).max(0);
            }
            KeyCode::Right => *draft.side_mut(side) += 1,
            KeyCode::Enter => {
                self.padding = draft;
                self.message = Some(format!(
                    "Паддинг: {} · итог {}×{}",
                    Padding::SIDES
                        .iter()
                        .enumerate()
                        .map(|(i, name)| format!("{} {}", name, draft.side(i)))
                        .collect::<Vec<_>>()
                        .join(", "),
                    self.sheet.padded_size(&draft).0,
                    self.sheet.padded_size(&draft).1
                ));
                self.mode = Mode::Editing;
                return;
            }
            KeyCode::Esc => {
                self.mode = Mode::Editing;
                return;
            }
            _ => {}
        }
        self.mode = Mode::PadEdit { side, draft };
    }

    /// The help card closes on any of the same keys.
    fn on_key_help(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?' | '/' | 'q' | 'Q') => {
                self.mode = Mode::Editing
            }
            _ => {}
        }
    }

    /// Put the selected palette color into the input.
    fn sync_color_input(&mut self) {
        if let Some((rgb, _)) = self.sheet.color_counts().get(self.color_pick) {
            self.color_input.set(&rgb.hex());
        }
    }

    fn move_cursor(&mut self, dx: i64, dy: i64) {
        self.cursor.0 += dx;
        self.cursor.1 += dy;
        self.clamp_offset();
    }

    /// Shift the camera so the cursor never comes closer to the canvas
    /// edges than `MARGIN_X` × `MARGIN_Y`.
    fn clamp_offset(&mut self) {
        let (w, h) = (self.sheet_size.0 as i64, self.sheet_size.1 as i64);
        if w > 0 {
            let mx = MARGIN_X.min((w - 1) / 2); // smaller screen — just center
            if self.cursor.0 < self.offset.0 + mx {
                self.offset.0 = self.cursor.0 - mx;
            }
            if self.cursor.0 > self.offset.0 + w - 1 - mx {
                self.offset.0 = self.cursor.0 - (w - 1 - mx);
            }
        }
        if h > 0 {
            let my = MARGIN_Y.min((h - 1) / 2);
            if self.cursor.1 < self.offset.1 + my {
                self.offset.1 = self.cursor.1 - my;
            }
            if self.cursor.1 > self.offset.1 + h - 1 - my {
                self.offset.1 = self.cursor.1 - (h - 1 - my);
            }
        }
    }

    /// Center the camera on the art and move the cursor to its middle
    /// (right after opening the cursor position is meaningless). An empty
    /// sheet centers on the cursor. Called from draw once the real canvas
    /// size is known.
    pub fn center_view(&mut self) {
        let (w, h) = (self.sheet_size.0 as i64, self.sheet_size.1 as i64);
        if w <= 0 || h <= 0 {
            return; // not drawn yet — retry on the next frame
        }
        if let Some(((min_x, min_y), (max_x, max_y))) = self.sheet.bounds() {
            self.cursor = ((min_x + max_x) / 2, (min_y + max_y) / 2);
        }
        self.offset = (self.cursor.0 - w / 2, self.cursor.1 - h / 2);
        self.clamp_offset();
        self.needs_center = false;
    }

    /// Apply a handler: type 1 edits the cell under the cursor,
    /// type 2 gets the whole sheet.
    fn apply_handler(&mut self, handler: Handler) {
        let ctx = Ctx { color: self.color };
        match handler {
            Handler::Cell(f) => match f(self.sheet.get(self.cursor), &ctx) {
                Some(data) => self.sheet.set(self.cursor, data),
                None => self.sheet.remove(self.cursor),
            },
            Handler::Sheet(f) => f(&mut self.sheet, self.cursor, &ctx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::CellData;

    /// Centering: cursor in the art middle, camera looks at it.
    #[test]
    fn center_view_centers_on_art() {
        let mut app = App::new();
        // Art in the (10..20, 5..15) quadrant.
        for x in 10..=20 {
            for y in 5..=15 {
                app.sheet.set((x, y), CellData::new((true, 1, 1)));
            }
        }
        app.sheet_size = (60, 30);
        app.center_view();
        assert_eq!(app.cursor, (15, 10)); // bounds middle
        assert_eq!(app.offset, (15 - 30, 10 - 15)); // cursor at screen center
        // Margins are respected (the cursor is exactly in the middle).
        let (ox, oy) = app.offset;
        assert!(app.cursor.0 >= ox + MARGIN_X && app.cursor.0 <= ox + 60 - 1 - MARGIN_X);
        assert!(app.cursor.1 >= oy + MARGIN_Y && app.cursor.1 <= oy + 30 - 1 - MARGIN_Y);
        assert!(!app.needs_center);
    }

    /// Empty sheet: cursor untouched, camera centers on it.
    #[test]
    fn center_view_empty_sheet() {
        let mut app = App::new();
        app.sheet_size = (60, 30);
        app.center_view();
        assert_eq!(app.cursor, (0, 0));
        assert_eq!(app.offset, (-30, -15));
        assert!(!app.needs_center);
    }

    /// Zero screen size: centering is deferred to the first frame.
    #[test]
    fn center_view_defers_on_zero_size() {
        let mut app = App::new();
        app.sheet_size = (0, 0);
        app.center_view();
        assert!(app.needs_center);
    }

    /// The camera keeps the cursor within the margins of the canvas.
    #[test]
    fn cursor_never_crosses_margin() {
        let mut app = App::new();
        app.sheet_size = (80, 24);
        app.clamp_offset();
        // Move the cursor around in big jumps.
        for i in -50..=50 {
            app.move_cursor(i * 7, -i * 3);
            let (ox, oy) = app.offset;
            let (w, h) = (80, 24);
            assert!(app.cursor.0 >= ox + MARGIN_X, "x left: iter {i}");
            assert!(app.cursor.0 <= ox + w - 1 - MARGIN_X, "x right: iter {i}");
            assert!(app.cursor.1 >= oy + MARGIN_Y, "y top: iter {i}");
            assert!(app.cursor.1 <= oy + h - 1 - MARGIN_Y, "y bottom: iter {i}");
        }
    }

    /// Opening an existing file: sheet is filled, name is remembered.
    #[test]
    fn open_existing_file() {
        let path = std::env::temp_dir().join("slicy_drawer_open_test.txt");
        std::fs::write(&path, "🭁").unwrap();
        let app = App::new().open(path.to_str());
        assert_eq!(app.file_name, path.to_string_lossy());
        assert_eq!(app.sheet.get((0, 0)), Some(CellData::new((true, 2, 0))));
        std::fs::remove_file(&path).ok();
    }

    /// A missing file is not an error: empty sheet, name set,
    /// the reason is visible in the status bar.
    #[test]
    fn open_missing_file_starts_empty() {
        let app = App::new().open(Some("/nonexistent/slicy_drawer_test.txt"));
        assert_eq!(app.file_name, "/nonexistent/slicy_drawer_test.txt");
        assert_eq!(app.sheet.size(), (0, 0));
        let message = app.message.expect("a message is expected");
        assert!(message.contains("Не открылся"));
    }

    /// No argument — nothing changes.
    #[test]
    fn open_without_path_is_noop() {
        let app = App::new().open(None);
        assert_eq!(app.file_name, "");
        assert_eq!(app.sheet.size(), (0, 0));
        assert_eq!(app.message, None);
    }

    /// Help: opened by ? and /, closed by Esc/?/Enter/q.
    #[test]
    fn help_opens_and_closes() {
        let mut app = App::new();
        app.on_key(KeyCode::Char('?'), KeyModifiers::NONE);
        assert_eq!(app.mode, Mode::Help);
        app.on_key(KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(app.mode, Mode::Editing);
        app.on_key(KeyCode::Char('/'), KeyModifiers::NONE);
        assert_eq!(app.mode, Mode::Help);
        app.on_key(KeyCode::Char('q'), KeyModifiers::NONE);
        assert_eq!(app.mode, Mode::Editing);
    }

    /// P: padding never goes below zero, sides wrap, Enter applies.
    #[test]
    fn pad_edit_clamps_and_applies() {
        let mut app = App::new();
        app.sheet_size = (80, 24);
        app.on_key(KeyCode::Char('p'), KeyModifiers::NONE);
        assert!(matches!(app.mode, Mode::PadEdit { side: 0, .. }));
        // Right -> 1, Left -> 0, Left -> 0 again (clamped), Right -> 1.
        app.on_key(KeyCode::Right, KeyModifiers::NONE);
        app.on_key(KeyCode::Left, KeyModifiers::NONE);
        app.on_key(KeyCode::Left, KeyModifiers::NONE);
        app.on_key(KeyCode::Right, KeyModifiers::NONE);
        if let Mode::PadEdit { draft, .. } = app.mode {
            assert_eq!(draft.side(0), 1);
        } else {
            panic!("should stay in PadEdit");
        }
        // Up from side 0 -> side 3 (wraps).
        app.on_key(KeyCode::Up, KeyModifiers::NONE);
        if let Mode::PadEdit { side, draft } = app.mode {
            assert_eq!(side, 3);
            assert_eq!(draft.side(3), 0); // Left at zero stays zero
        }
        app.on_key(KeyCode::Right, KeyModifiers::NONE);
        app.on_key(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(app.mode, Mode::Editing);
        assert_eq!(app.padding.side(0), 1);
        assert_eq!(app.padding.side(3), 1);
    }
}
