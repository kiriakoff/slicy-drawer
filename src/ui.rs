//! Drawing: canvas, status bar and dialogs.

use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph},
};

use crate::app::{App, FORMAT_ITEMS, HELP_ITEMS, MENU_ITEMS, Mode, Purpose};
use crate::color::Rgb;
use crate::sheet::Padding;

pub fn draw(f: &mut Frame, app: &mut App) {
    let chunks = Layout::vertical([
        Constraint::Min(1),    // canvas
        Constraint::Length(1), // status
    ])
    .split(f.area());

    draw_sheet(f, app, chunks[0]);
    draw_status(f, app, chunks[1]);

    match app.mode {
        Mode::Menu { focus } => draw_menu(f, focus, f.area()),
        Mode::InputName { purpose } => draw_name_input(f, app, purpose, f.area()),
        Mode::ChooseFormat { focus } => draw_format(f, focus, f.area()),
        Mode::PadEdit { side, draft } => draw_padding(f, app, side, draft, f.area()),
        Mode::InputColor => draw_color_input(f, app, f.area()),
        Mode::Help => draw_help(f, f.area()),
        Mode::Editing => {}
    }
}

fn draw_sheet(f: &mut Frame, app: &mut App, area: Rect) {
    let file = if app.file_name.is_empty() {
        "untitled".to_string()
    } else {
        app.file_name.clone()
    };
    let title = Line::from(vec![
        Span::styled(
            " slicy-drawer ",
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{file} · view at ({}, {})", app.offset.0, app.offset.1),
            Style::new().fg(Color::DarkGray),
        ),
    ]);
    let block = Block::bordered().title(title);
    let inner = block.inner(area);
    app.sheet_size = (inner.width, inner.height);
    // The real canvas size is known only here — center the camera.
    if app.needs_center {
        app.center_view();
    }
    f.render_widget(block, area);

    // Sheet grid: codes -> glyphs, colored cells as separate spans.
    let (ox, oy) = app.offset;
    let mut lines = Vec::with_capacity(inner.height as usize);
    for ry in 0..inner.height {
        let gy = oy + ry as i64;
        let mut spans: Vec<Span> = Vec::new();
        let mut buf = String::new();
        let mut buf_color: Option<Rgb> = None;
        for rx in 0..inner.width {
            let gx = ox + rx as i64;
            let color = app.sheet.get((gx, gy)).and_then(|c| c.color);
            if color != buf_color {
                if !buf.is_empty() {
                    spans.push(cell_span(std::mem::take(&mut buf), buf_color));
                }
                buf_color = color;
            }
            buf.push(app.sheet.glyph_at((gx, gy)));
        }
        if !buf.is_empty() {
            spans.push(cell_span(buf, buf_color));
        }
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines), inner);

    // Cursor: an inverted cell (solid block on empty, glyph on occupied).
    if inner.width > 0 && inner.height > 0 {
        let cx = inner.x as i64 + (app.cursor.0 - ox);
        let cy = inner.y as i64 + (app.cursor.1 - oy);
        let in_x = cx >= inner.x as i64 && cx < inner.x as i64 + inner.width as i64;
        let in_y = cy >= inner.y as i64 && cy < inner.y as i64 + inner.height as i64;
        if in_x && in_y {
            let cursor = Paragraph::new(app.sheet.glyph_at(app.cursor).to_string())
                .style(Style::new().add_modifier(Modifier::REVERSED));
            f.render_widget(cursor, Rect::new(cx as u16, cy as u16, 1, 1));
        }
    }
}

/// A span of same-colored cells.
fn cell_span(text: String, color: Option<Rgb>) -> Span<'static> {
    match color {
        Some(rgb) => Span::styled(text, Style::new().fg(rgb.to_ratatui())),
        None => Span::raw(text),
    }
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let (aw, ah) = app.sheet.padded_size(&app.padding);
    let left = Line::from(vec![
        Span::styled(
            format!(" X:{:>5} Y:{:>5} ", app.cursor.0, app.cursor.1),
            Style::new().fg(Color::Cyan),
        ),
        // Current color swatch.
        Span::styled("██", Style::new().fg(app.color.to_ratatui())),
        Span::styled(
            format!("{} ", app.color.hex()),
            Style::new().fg(Color::DarkGray),
        ),
        Span::styled(format!("art: {aw}×{ah} "), Style::new().fg(Color::DarkGray)),
    ]);
    f.render_widget(Paragraph::new(left), area);

    // Right side: a status message, or the help hint.
    let right = match &app.message {
        Some(msg) => {
            let style = if msg.starts_with("Ошибка") || msg.starts_with("Не похоже") {
                Style::new().fg(Color::Red)
            } else {
                Style::new().fg(Color::Green)
            };
            Line::styled(format!("{msg} "), style)
        }
        None => Line::styled("[?] help ", Style::new().fg(Color::DarkGray)),
    };
    f.render_widget(Paragraph::new(right).alignment(Alignment::Right), area);
}

/// Floating card with all key bindings (`?`).
fn draw_help(f: &mut Frame, area: Rect) {
    let pop = centered_rect(52, HELP_ITEMS.len() as u16 + 4, area);
    f.render_widget(Clear, pop);
    let block = Block::bordered()
        .title(" Controls ")
        .border_style(Color::Cyan);
    let inner = block.inner(pop);
    f.render_widget(block, pop);

    let key_width = HELP_ITEMS
        .iter()
        .map(|(key, _)| key.chars().count())
        .max()
        .unwrap_or(0);
    let mut lines = Vec::new();
    for (key, desc) in HELP_ITEMS {
        lines.push(Line::from(vec![
            Span::styled(
                format!("{key:<key_width$}    "),
                Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::raw(desc),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(
        "Esc / ? — close",
        Style::new().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_menu(f: &mut Frame, focus: usize, area: Rect) {
    let pop = centered_rect(30, 8, area);
    f.render_widget(Clear, pop);
    let block = Block::bordered()
        .title(" Меню ")
        .border_style(Color::Yellow);
    let inner = block.inner(pop);
    f.render_widget(block, pop);

    let pad = (inner.width as usize).saturating_sub(2);
    let mut lines = Vec::new();
    for (i, item) in MENU_ITEMS.iter().enumerate() {
        let style = if i == focus {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        lines.push(Line::styled(format!(" {:<pad$}", item, pad = pad), style));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(
        " ↑↓ выбор · Enter ок · Esc отмена",
        Style::new().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_format(f: &mut Frame, focus: usize, area: Rect) {
    let pop = centered_rect(36, 6, area);
    f.render_widget(Clear, pop);
    let block = Block::bordered()
        .title(" Формат сохранения ")
        .border_style(Color::Yellow);
    let inner = block.inner(pop);
    f.render_widget(block, pop);

    let pad = (inner.width as usize).saturating_sub(2);
    let mut lines = Vec::new();
    for (i, item) in FORMAT_ITEMS.iter().enumerate() {
        let style = if i == focus {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        lines.push(Line::styled(format!(" {:<pad$}", item, pad = pad), style));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(
        " ↑↓ выбор · Enter сохранить · Esc назад",
        Style::new().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_name_input(f: &mut Frame, app: &App, purpose: Purpose, area: Rect) {
    let action = match purpose {
        Purpose::Save => "сохранить",
        Purpose::Load => "загрузить",
    };
    let pop = centered_rect(52, 5, area);
    f.render_widget(Clear, pop);
    let block = Block::bordered()
        .title(format!(" Имя файла (Enter — {action}, Esc — отмена) "))
        .border_style(Color::Yellow);
    let inner = block.inner(pop);
    f.render_widget(block, pop);

    let (before, after) = app.name_input.split_at_cursor();
    let line = Line::from(vec![
        Span::raw(before.to_string()),
        Span::styled("█", Style::new().fg(Color::Cyan)),
        Span::raw(after.to_string()),
    ]);
    f.render_widget(Paragraph::new(line), inner);
}

/// Color form: live-validated input + palette of used colors.
fn draw_color_input(f: &mut Frame, app: &mut App, area: Rect) {
    let palette = app.sheet.color_counts();
    let visible = palette.len().min(5);
    let pop = centered_rect(44, 5 + visible as u16, area);
    f.render_widget(Clear, pop);
    let block = Block::bordered()
        .title(" Цвет RGB (255,128,0 или #ff8000) ")
        .border_style(app.color.to_ratatui());
    let inner = block.inner(pop);
    f.render_widget(block, pop);

    // Live validation: the result is visible while typing.
    let parsed = Rgb::parse(app.color_input.value().trim());
    let (before, after) = app.color_input.split_at_cursor();
    let mut lines = vec![
        Line::from(vec![
            Span::raw(before.to_string()),
            Span::styled(
                "█",
                Style::new().fg(parsed.unwrap_or(app.color).to_ratatui()),
            ),
            Span::raw(after.to_string()),
        ]),
        match parsed {
            Some(rgb) => Line::from(vec![
                Span::styled("██", Style::new().fg(rgb.to_ratatui())),
                Span::styled(
                    format!(" {} · Enter применить", rgb.hex()),
                    Style::new().fg(Color::Green),
                ),
            ]),
            None if app.color_input.value().is_empty() => Line::styled(
                format!("текущий: {} · Enter применить", app.color.hex()),
                Style::new().fg(Color::DarkGray),
            ),
            None => Line::styled(
                "× не похоже на цвет: 255,128,0 или #ff8000",
                Style::new().fg(Color::Red),
            ),
        },
    ];

    // Palette: the scroll window keeps the picked color visible.
    if visible > 0 {
        let max_start = palette.len().saturating_sub(visible);
        let mut scroll = app.color_scroll.min(max_start);
        if app.color_pick >= scroll + visible {
            scroll = app.color_pick + 1 - visible;
        }
        if app.color_pick < scroll {
            scroll = app.color_pick;
        }
        app.color_scroll = scroll;

        for (i, (rgb, count)) in palette
            .iter()
            .enumerate()
            .take(scroll + visible)
            .skip(scroll)
        {
            let text_style = if i == app.color_pick {
                Style::new()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            lines.push(Line::from(vec![
                Span::styled("██", Style::new().fg(rgb.to_ratatui())),
                Span::styled(format!(" {} ×{count}", rgb.hex()), text_style),
            ]));
        }
    }

    lines.push(Line::styled(
        "↑↓ палитра · Enter ок · Esc отмена",
        Style::new().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(lines), inner);
}

/// Padding dialog: ↑↓ — side, ←→ — value, bottom shows the resulting size.
fn draw_padding(f: &mut Frame, app: &App, side: usize, draft: Padding, area: Rect) {
    let pop = centered_rect(44, 8, area);
    f.render_widget(Clear, pop);
    let block = Block::bordered()
        .title(" Паддинг сохранения ")
        .border_style(Color::Yellow);
    let inner = block.inner(pop);
    f.render_widget(block, pop);

    let mut lines = Vec::new();
    for (i, label) in Padding::SIDES.iter().enumerate() {
        let marker = if i == side { "> " } else { "  " };
        let style = if i == side {
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        lines.push(Line::styled(
            format!("{marker}{label:<8} {:>3}", draft.side(i)),
            style,
        ));
    }
    let (w, h) = app.sheet.padded_size(&draft);
    lines.push(Line::from(""));
    lines.push(Line::styled(
        format!("итоговый размер: {w}×{h}"),
        Style::new().fg(Color::Green),
    ));
    lines.push(Line::styled(
        "↑↓ сторона · ←→ значение · Enter ок · Esc отмена",
        Style::new().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(lines), inner);
}

/// A rect centered in `area`.
fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let [_, mid, _] = Layout::vertical([
        Constraint::Length(area.height.saturating_sub(height) / 2),
        Constraint::Length(height),
        Constraint::Length(area.height.saturating_sub(height) / 2),
    ])
    .areas(area);
    let [_, mid, _] = Layout::horizontal([
        Constraint::Length(mid.width.saturating_sub(width) / 2),
        Constraint::Length(width),
        Constraint::Length(mid.width.saturating_sub(width) / 2),
    ])
    .areas(mid);
    mid
}
