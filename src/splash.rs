//! Startup welcome view, following the centered-panel layout used by Tuxedo.

use crate::config::expand_home;
use crate::theme::Theme;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};
use ratatui_image::{Resize, StatefulImage, picker::Picker, protocol::StatefulProtocol};
use std::{fs, path::PathBuf, time::Duration};

const SVG: &[u8] = include_bytes!("../assets/grayjay-logo.svg");
pub const WIDTH: u16 = 64;
/// Panel height in cells; the logo is capped separately because image protocols
/// may use two pixels per cell.
pub const HEIGHT: u16 = 16;
/// Halfblocks/kitty pickers stretch the logo over two vertical pixels per cell.
const LOGO_MAX_COLUMNS: u16 = 56 / 2;
const LOGO_MAX_ROWS: u16 = 24 / 2;
const CHOICES: &[&str] = &["Open Export", "Quit"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Nothing,
    Select(usize),
    Open,
    Quit,
}

fn menu_action(key: &KeyEvent, selected: usize) -> MenuAction {
    if key.kind != KeyEventKind::Press {
        return MenuAction::Nothing;
    }
    match key.code {
        KeyCode::Left | KeyCode::Up | KeyCode::Char('h') | KeyCode::Char('k') => {
            MenuAction::Select(selected.saturating_sub(1))
        }
        KeyCode::Right | KeyCode::Down | KeyCode::Char('l') | KeyCode::Char('j') | KeyCode::Tab => {
            MenuAction::Select((selected + 1).min(CHOICES.len() - 1))
        }
        KeyCode::BackTab => MenuAction::Select(selected.saturating_sub(1)),
        KeyCode::Enter if selected == 0 => MenuAction::Open,
        KeyCode::Enter => MenuAction::Quit,
        KeyCode::Char('q') | KeyCode::Esc => MenuAction::Quit,
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => MenuAction::Quit,
        _ => MenuAction::Nothing,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PathSubmission {
    Open(PathBuf),
    Error(String),
}

fn submit_path(input: &str) -> PathSubmission {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return PathSubmission::Error("Type an archive path first.".into());
    }
    let path = expand_home(trimmed);
    if path.is_file() {
        PathSubmission::Open(path)
    } else {
        PathSubmission::Error(format!(
            "File not found: {}. Enter another path:",
            path.display()
        ))
    }
}

fn prompt_path(
    terminal: &mut ratatui::DefaultTerminal,
    theme: Theme,
) -> color_eyre::Result<Option<PathBuf>> {
    let mut input = String::new();
    let mut cursor = 0usize;
    let mut message = String::from("Enter a path (relative to this directory; ~ means your home):");
    loop {
        terminal.draw(|frame| {
            let panel = centered(frame.area(), WIDTH, HEIGHT);
            frame.render_widget(Clear, panel);
            let block = Block::default()
                .borders(Borders::ALL)
                .title(" Open Export ")
                .title_bottom(Line::from(" Enter open · Esc/Ctrl-C back ").right_aligned())
                .style(Style::default().bg(theme.popup_bg).fg(theme.text))
                .border_style(Style::default().fg(theme.border));
            let inner = block.inner(panel);
            frame.render_widget(block, panel);
            // Keep the cursor visible in a panel narrower than a full path by
            // scrolling the text, leaving one cell for the cursor itself.
            let visible_width = usize::from(inner.width.saturating_sub(1)).max(1);
            let offset = cursor.saturating_sub(visible_width);
            let visible: String = input.chars().skip(offset).take(visible_width + 1).collect();
            let lines = vec![
                Line::raw(""),
                Line::from(if input.is_empty() {
                    Span::styled("path/to/export.zip", Style::default().fg(theme.muted))
                } else {
                    Span::styled(visible, Style::default().fg(theme.text))
                }),
                Line::raw(""),
                Line::raw(message.clone()),
            ];
            frame.render_widget(
                Paragraph::new(lines)
                    .style(Style::default().fg(theme.text).bg(theme.popup_bg))
                    .wrap(Wrap { trim: false }),
                inner,
            );
            let cursor_x = inner.x.saturating_add((cursor - offset) as u16);
            frame.set_cursor_position(Position::new(cursor_x, inner.y.saturating_add(1)));
        })?;
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Paste(text) => {
                    let insertion: String = text.chars().filter(|c| !c.is_control()).collect();
                    insert_at_cursor(&mut input, &mut cursor, &insertion);
                }
                Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Esc => return Ok(None),
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        return Ok(None);
                    }
                    KeyCode::Enter => match submit_path(&input) {
                        PathSubmission::Open(path) => return Ok(Some(path)),
                        PathSubmission::Error(text) => message = text,
                    },
                    KeyCode::Backspace => delete_before_cursor(&mut input, &mut cursor),
                    KeyCode::Delete => delete_at_cursor(&mut input, cursor),
                    KeyCode::Left => cursor = cursor.saturating_sub(1),
                    KeyCode::Right => cursor = (cursor + 1).min(input.chars().count()),
                    KeyCode::Home => cursor = 0,
                    KeyCode::End => cursor = input.chars().count(),
                    KeyCode::Tab => {
                        if let Some(completion) = complete_path(&input, cursor) {
                            insert_at_cursor(&mut input, &mut cursor, &completion);
                        }
                    }
                    KeyCode::Char(c) => insert_at_cursor(&mut input, &mut cursor, &c.to_string()),
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

fn char_byte_index(value: &str, char_index: usize) -> usize {
    value
        .char_indices()
        .nth(char_index)
        .map_or(value.len(), |(i, _)| i)
}

fn insert_at_cursor(input: &mut String, cursor: &mut usize, value: &str) {
    let byte_index = char_byte_index(input, *cursor);
    input.insert_str(byte_index, value);
    *cursor += value.chars().count();
}

fn delete_before_cursor(input: &mut String, cursor: &mut usize) {
    if *cursor == 0 {
        return;
    }
    let start = char_byte_index(input, *cursor - 1);
    let end = char_byte_index(input, *cursor);
    input.replace_range(start..end, "");
    *cursor -= 1;
}

fn delete_at_cursor(input: &mut String, cursor: usize) {
    if cursor >= input.chars().count() {
        return;
    }
    let start = char_byte_index(input, cursor);
    let end = char_byte_index(input, cursor + 1);
    input.replace_range(start..end, "");
}

fn complete_path(input: &str, cursor: usize) -> Option<String> {
    let prefix = input.chars().take(cursor).collect::<String>();
    let component_start = prefix.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let dir_text = &prefix[..component_start];
    let dir = if dir_text.is_empty() {
        PathBuf::from(".")
    } else {
        expand_home(dir_text)
    };
    let component = &prefix[component_start..];
    let entries = fs::read_dir(dir).ok()?;
    let mut names = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with(component)
                .then_some((name, entry.path().is_dir()))
        })
        .collect::<Vec<_>>();
    names.sort_by(|a, b| a.0.cmp(&b.0));
    if names.is_empty() {
        return None;
    }
    let common = names
        .iter()
        .map(|(name, _)| name.as_str())
        .reduce(common_prefix)?;
    let mut addition = common
        .chars()
        .skip(component.chars().count())
        .collect::<String>();
    if names.len() == 1 && names[0].1 && !addition.ends_with('/') {
        addition.push(std::path::MAIN_SEPARATOR);
    }
    (!addition.is_empty()).then_some(addition)
}

fn common_prefix<'a>(left: &'a str, right: &'a str) -> &'a str {
    let len = left
        .chars()
        .zip(right.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    &left[..len]
}

pub(crate) fn welcome_panel(area: Rect) -> Rect {
    centered(area, WIDTH, HEIGHT)
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

fn rasterize_svg() -> Option<image::DynamicImage> {
    let tree = resvg::usvg::Tree::from_data(
        SVG,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .ok()?;
    let size = tree.size().to_int_size();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    let rgba = image::RgbaImage::from_raw(size.width(), size.height(), pixmap.take())?;
    Some(image::DynamicImage::ImageRgba8(rgba))
}

pub(crate) fn render(
    frame: &mut ratatui::Frame<'_>,
    panel: Rect,
    image: &mut Option<StatefulProtocol>,
    selected: usize,
    theme: Theme,
) {
    frame.render_widget(Clear, panel);
    let block = Block::default()
        .borders(Borders::ALL)
        .style(Style::default().bg(theme.popup_bg).fg(theme.text))
        .border_style(Style::default().fg(theme.border))
        .title(Line::from(Span::styled(
            format!(" Grayjay Export v{} · welcome ", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        )))
        .title_bottom(Line::from(" Enter confirm · ←/→ or h/l move · q/Esc quit ").right_aligned());
    let inner = block.inner(panel);
    frame.render_widget(block, panel);
    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);
    if let Some(protocol) = image.as_mut() {
        frame.render_stateful_widget(
            StatefulImage::default().resize(Resize::Scale(None)),
            centered(
                parts[0],
                parts[0].width.min(LOGO_MAX_COLUMNS),
                parts[0].height.min(LOGO_MAX_ROWS),
            ),
            protocol,
        );
    }
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "No export_*.zip found in the current directory.",
            Style::default().fg(theme.muted),
        )))
        .alignment(Alignment::Center),
        parts[1],
    );
    frame.render_widget(
        Paragraph::new(Line::from(
            CHOICES
                .iter()
                .enumerate()
                .map(|(i, label)| {
                    let marker = if i == selected { "› " } else { "  " };
                    Span::styled(
                        format!("{marker}{label}   "),
                        Style::default().fg(if i == selected {
                            theme.accent
                        } else {
                            theme.muted
                        }),
                    )
                })
                .collect::<Vec<_>>(),
        ))
        .alignment(Alignment::Center),
        parts[2],
    );
    frame.render_widget(Paragraph::new(""), parts[3]);
}

pub fn select_export(
    terminal: &mut ratatui::DefaultTerminal,
    theme: Theme,
) -> color_eyre::Result<Option<PathBuf>> {
    let mut selected = 0;
    let mut image = rasterize_svg().and_then(|svg| {
        let picker = Picker::from_query_stdio().ok()?;
        Some(picker.new_resize_protocol(svg))
    });
    let mut redraw = true;
    loop {
        if redraw {
            terminal.draw(|frame| {
                render(
                    frame,
                    welcome_panel(frame.area()),
                    &mut image,
                    selected,
                    theme,
                )
            })?;
            redraw = false;
        }
        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) => match menu_action(&key, selected) {
                MenuAction::Select(next) => {
                    if next != selected {
                        selected = next;
                        redraw = true;
                    }
                }
                MenuAction::Open => return prompt_path(terminal, theme),
                MenuAction::Quit => return Ok(None),
                MenuAction::Nothing => {}
            },
            // The panel is centered, so a resize has to redraw it.
            Event::Resize(..) => redraw = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_expansion_handles_tilde_forms_only() {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .or_else(|| directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()))
            .unwrap();
        assert_eq!(expand_home("~"), home);
        assert_eq!(
            expand_home("~/Downloads/export.zip"),
            home.join("Downloads/export.zip")
        );
        assert_eq!(
            expand_home("~someone/export.zip"),
            PathBuf::from("~someone/export.zip")
        );
    }

    #[test]
    fn menu_keys_select_open_or_quit() {
        let press = |code| KeyEvent::new(code, KeyModifiers::empty());
        for code in [
            KeyCode::Right,
            KeyCode::Down,
            KeyCode::Char('l'),
            KeyCode::Char('j'),
            KeyCode::Tab,
        ] {
            assert_eq!(
                menu_action(&press(code), 0),
                MenuAction::Select(1),
                "expected {code:?} to select next"
            );
        }
        for code in [
            KeyCode::Left,
            KeyCode::Up,
            KeyCode::Char('h'),
            KeyCode::Char('k'),
            KeyCode::BackTab,
        ] {
            assert_eq!(
                menu_action(&press(code), 1),
                MenuAction::Select(0),
                "expected {code:?} to select previous"
            );
        }
        assert_eq!(
            menu_action(&press(KeyCode::Left), 0),
            MenuAction::Select(0),
            "selection cannot move above the first item"
        );
        assert_eq!(
            menu_action(&press(KeyCode::Right), 1),
            MenuAction::Select(1),
            "selection cannot move past the last item"
        );
        assert_eq!(menu_action(&press(KeyCode::Enter), 0), MenuAction::Open);
        assert_eq!(menu_action(&press(KeyCode::Enter), 1), MenuAction::Quit);
        assert_eq!(menu_action(&press(KeyCode::Char('q')), 0), MenuAction::Quit);
        assert_eq!(menu_action(&press(KeyCode::Esc), 1), MenuAction::Quit);
        assert_eq!(
            menu_action(&KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL), 0),
            MenuAction::Quit
        );
        let release =
            KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::empty(), KeyEventKind::Release);
        assert_eq!(menu_action(&release, 0), MenuAction::Nothing);
    }

    #[test]
    fn path_submission_requires_a_file_and_allows_correction() {
        assert!(matches!(
            submit_path("   "),
            PathSubmission::Error(message) if message.contains("Type an archive path")
        ));

        let dir = std::env::temp_dir().join(format!("grayjay-submit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("export.zip");
        std::fs::write(&archive, b"").unwrap();

        let missing = submit_path(&dir.join("missing.zip").display().to_string());
        assert!(matches!(
            &missing,
            PathSubmission::Error(message)
                if message.contains("File not found") && message.contains("missing.zip")
        ));

        assert_eq!(
            submit_path(&format!(" {} ", archive.display())),
            PathSubmission::Open(archive.clone())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn welcome_panel_is_centered_and_clamped_to_the_terminal() {
        assert_eq!(
            welcome_panel(Rect::new(0, 0, 120, 30)),
            Rect::new(28, 7, WIDTH, HEIGHT)
        );
        assert_eq!(
            welcome_panel(Rect::new(0, 0, 40, 10)),
            Rect::new(0, 0, 40, 10),
            "a small terminal shrinks the panel instead of overflowing"
        );
    }

    #[test]
    fn prompt_edits_at_cursor_without_breaking_utf8() {
        let mut input = String::from("abé");
        let mut cursor = 2;
        insert_at_cursor(&mut input, &mut cursor, "x");
        assert_eq!(input, "abxé");
        delete_before_cursor(&mut input, &mut cursor);
        assert_eq!(input, "abé");
        assert_eq!(cursor, 2);
        delete_at_cursor(&mut input, cursor);
        assert_eq!(input, "ab");
    }

    #[test]
    fn completion_extends_a_unique_path_prefix() {
        let dir = std::env::temp_dir().join(format!("grayjay-completion-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("export_example.zip"), b"").unwrap();
        let input = format!("{}/export_ex", dir.display());
        assert_eq!(
            complete_path(&input, input.chars().count()).as_deref(),
            Some("ample.zip")
        );
        let _ = std::fs::remove_file(dir.join("export_example.zip"));
        let _ = std::fs::remove_dir(dir);
    }

    #[test]
    fn completion_adds_a_separator_for_a_unique_directory() {
        let dir =
            std::env::temp_dir().join(format!("grayjay-completion-dir-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("archives_2026")).unwrap();
        let input = format!("{}/archives", dir.display());
        let expected = format!("_2026{}", std::path::MAIN_SEPARATOR);
        assert_eq!(
            complete_path(&input, input.chars().count()).as_deref(),
            Some(expected.as_str())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn completion_extends_the_common_prefix_of_several_entries() {
        let dir =
            std::env::temp_dir().join(format!("grayjay-completion-prefix-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("alpha")).unwrap();
        std::fs::create_dir_all(dir.join("alpine")).unwrap();
        let input = format!("{}/al", dir.display());
        assert_eq!(
            complete_path(&input, input.chars().count()).as_deref(),
            Some("p"),
            "the shared directory prefix is extended without a separator"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
