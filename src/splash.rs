//! Startup welcome view, following the centered-panel layout used by Tuxedo.

use crate::theme::Theme;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};
use ratatui_image::{Resize, StatefulImage, picker::Picker, protocol::StatefulProtocol};
use std::{fs, path::PathBuf, time::Duration};

const SVG: &[u8] = include_bytes!("../assets/grayjay-logo.svg");
pub const WIDTH: u16 = 64;
pub const HEIGHT: u16 = 32 / 2;
const CHOICES: &[&str] = &["Open Export", "Quit"];

fn expand_home(path: &str) -> PathBuf {
    if (path == "~" || path.starts_with("~/") || path.starts_with("~\\"))
        && let Some(home) = directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf())
    {
        if path == "~" {
            return home;
        }
        return home.join(&path[2..]);
    }
    PathBuf::from(path)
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
                .title_bottom(Line::from(" Enter open · Esc back ").right_aligned())
                .style(Style::default().bg(theme.popup_bg).fg(theme.text))
                .border_style(Style::default().fg(theme.border));
            let inner = block.inner(panel);
            frame.render_widget(block, panel);
            let lines = vec![
                Line::raw(""),
                Line::from(if input.is_empty() {
                    Span::styled(
                        "./export_2026-12-13_1200.zip",
                        Style::default().fg(theme.muted),
                    )
                } else {
                    Span::styled(input.clone(), Style::default().fg(theme.text))
                }),
                Line::raw(""),
                Line::raw(message.clone()),
            ];
            frame.render_widget(
                Paragraph::new(lines).style(Style::default().fg(theme.text).bg(theme.popup_bg)),
                inner,
            );
            let cursor_x = inner
                .x
                .saturating_add(cursor.min(usize::from(inner.width.saturating_sub(1))) as u16);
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
                    KeyCode::Enter => {
                        let path = expand_home(input.trim());
                        if path.is_file() {
                            return Ok(Some(path));
                        }
                        message =
                            format!("File not found: {}. Enter another path:", path.display());
                    }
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
            " Grayjay · welcome ",
            Style::default()
                .fg(theme.title)
                .add_modifier(Modifier::BOLD),
        )))
        .title_bottom(Line::from(" q/Esc close · h/l selected ").right_aligned());
    let inner = block.inner(panel);
    frame.render_widget(block, panel);
    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);
    if let Some(protocol) = image.as_mut() {
        frame.render_stateful_widget(
            StatefulImage::default().resize(Resize::Scale(None)),
            centered(
                parts[0],
                parts[0].width.min(56 / 2),
                parts[0].height.min(24 / 2),
            ),
            protocol,
        );
    }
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
        parts[1],
    );
    frame.render_widget(Paragraph::new(""), parts[2]);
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
    loop {
        terminal.draw(|frame| {
            render(
                frame,
                centered(frame.area(), WIDTH, HEIGHT),
                &mut image,
                selected,
                theme,
            )
        })?;
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            match key.code {
                KeyCode::Up | KeyCode::Char('h') => selected = selected.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('l') => {
                    selected = (selected + 1).min(CHOICES.len() - 1)
                }
                KeyCode::Enter => {
                    return if selected == 0 {
                        prompt_path(terminal, theme)
                    } else {
                        Ok(None)
                    };
                }
                KeyCode::Char('q') | KeyCode::Esc => return Ok(None),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_expansion_handles_tilde_forms_only() {
        let home = directories::UserDirs::new()
            .unwrap()
            .home_dir()
            .to_path_buf();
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
}
