use super::helpers::{centered_rect, sanitize_paste, truncate};
use super::*;

#[derive(Clone, Copy)]
enum Scope {
    Normal,
    NormalEditable,
    NormalSelected,
    NormalList,
    NormalTab(Tab),
    NormalTabSelected(Tab),
    NormalUndo,
    Mode(InputMode),
    EditingSingleLine,
    EditingMultiline,
    PropertySelected,
    GroupSelected,
    GroupUrlSelected,
}

#[derive(Clone, Copy)]
enum Dispatch {
    Key(KeyCode, KeyModifiers),
    Quit,
    Suspend,
}

#[derive(Clone, Copy)]
struct Command {
    label: &'static str,
    keys: &'static str,
    scope: Scope,
    dispatch: Dispatch,
}

const fn key(label: &'static str, keys: &'static str, scope: Scope, code: KeyCode) -> Command {
    Command {
        label,
        keys,
        scope,
        dispatch: Dispatch::Key(code, KeyModifiers::empty()),
    }
}

const fn ctrl_key(label: &'static str, keys: &'static str, scope: Scope, code: KeyCode) -> Command {
    Command {
        label,
        keys,
        scope,
        dispatch: Dispatch::Key(code, KeyModifiers::CONTROL),
    }
}

const COMMANDS: &[Command] = &[
    key("next section", "→ / Tab", Scope::Normal, KeyCode::Right),
    key(
        "previous section",
        "← / Shift-Tab",
        Scope::Normal,
        KeyCode::Left,
    ),
    key(
        "move selection down",
        "j",
        Scope::NormalList,
        KeyCode::Char('j'),
    ),
    key(
        "move selection up",
        "k",
        Scope::NormalList,
        KeyCode::Char('k'),
    ),
    key("scroll detail down", "↓", Scope::Normal, KeyCode::Down),
    key("scroll detail up", "↑", Scope::Normal, KeyCode::Up),
    key("first item", "g / Home", Scope::NormalList, KeyCode::Home),
    key("last item", "G / End", Scope::NormalList, KeyCode::End),
    key(
        "filter current section",
        "/",
        Scope::NormalList,
        KeyCode::Char('/'),
    ),
    key("add item", "a", Scope::NormalEditable, KeyCode::Char('a')),
    key(
        "edit selected item",
        "e / Enter",
        Scope::NormalSelected,
        KeyCode::Enter,
    ),
    key(
        "delete selected item",
        "x / Delete",
        Scope::NormalSelected,
        KeyCode::Char('x'),
    ),
    key(
        "undo last change",
        "u",
        Scope::NormalUndo,
        KeyCode::Char('u'),
    ),
    key(
        "cycle sort order",
        "o",
        Scope::NormalList,
        KeyCode::Char('o'),
    ),
    key(
        "remove duplicate URLs",
        "d",
        Scope::NormalTab(Tab::Subscriptions),
        KeyCode::Char('d'),
    ),
    key(
        "remove duplicate URLs",
        "d",
        Scope::NormalTab(Tab::Groups),
        KeyCode::Char('d'),
    ),
    key(
        "remove duplicate URLs",
        "d",
        Scope::NormalTab(Tab::History),
        KeyCode::Char('d'),
    ),
    key(
        "merge another export",
        "m",
        Scope::Normal,
        KeyCode::Char('m'),
    ),
    key(
        "rebuild video and channel caches",
        "R",
        Scope::Normal,
        KeyCode::Char('R'),
    ),
    key(
        "edit plugin settings",
        "p",
        Scope::NormalTabSelected(Tab::Plugins),
        KeyCode::Char('p'),
    ),
    key(
        "prune history",
        "p",
        Scope::NormalTab(Tab::History),
        KeyCode::Char('p'),
    ),
    key("save archive", "s", Scope::Normal, KeyCode::Char('s')),
    ctrl_key(
        "save with unparsed data",
        "Ctrl-S",
        Scope::Normal,
        KeyCode::Char('s'),
    ),
    key("save archive as", "S", Scope::Normal, KeyCode::Char('S')),
    key("reload archive", "r", Scope::Normal, KeyCode::Char('r')),
    key("open config menu", "c", Scope::Normal, KeyCode::Char('c')),
    key("cycle color theme", "t", Scope::Normal, KeyCode::Char('t')),
    key("open help", "? / F1", Scope::Normal, KeyCode::Char('?')),
    Command {
        label: "quit",
        keys: "q / Ctrl-C",
        scope: Scope::Normal,
        dispatch: Dispatch::Quit,
    },
    Command {
        label: "suspend",
        keys: "Ctrl-Z",
        scope: Scope::Normal,
        dispatch: Dispatch::Suspend,
    },
    key(
        "confirm delete",
        "y",
        Scope::Mode(InputMode::ConfirmDelete),
        KeyCode::Char('y'),
    ),
    key(
        "cancel delete",
        "n / Esc",
        Scope::Mode(InputMode::ConfirmDelete),
        KeyCode::Char('n'),
    ),
    key(
        "confirm discard",
        "y",
        Scope::Mode(InputMode::ConfirmDiscard),
        KeyCode::Char('y'),
    ),
    key(
        "keep editing",
        "n / Esc",
        Scope::Mode(InputMode::ConfirmDiscard),
        KeyCode::Char('n'),
    ),
    key(
        "overwrite changed archive",
        "y",
        Scope::Mode(InputMode::ConfirmExternalChange),
        KeyCode::Char('y'),
    ),
    key(
        "reload changed archive",
        "r",
        Scope::Mode(InputMode::ConfirmExternalChange),
        KeyCode::Char('r'),
    ),
    key(
        "keep editing",
        "n / Esc",
        Scope::Mode(InputMode::ConfirmExternalChange),
        KeyCode::Char('n'),
    ),
    key(
        "apply filter",
        "Enter",
        Scope::Mode(InputMode::Filter),
        KeyCode::Enter,
    ),
    key(
        "clear filter",
        "Esc",
        Scope::Mode(InputMode::Filter),
        KeyCode::Esc,
    ),
    key(
        "delete filter character",
        "Backspace",
        Scope::Mode(InputMode::Filter),
        KeyCode::Backspace,
    ),
    key(
        "choose prune rule",
        "Enter",
        Scope::Mode(InputMode::PruneMenu),
        KeyCode::Enter,
    ),
    key(
        "cancel prune",
        "Esc",
        Scope::Mode(InputMode::PruneMenu),
        KeyCode::Esc,
    ),
    key(
        "continue prune",
        "Enter",
        Scope::Mode(InputMode::PruneInput),
        KeyCode::Enter,
    ),
    key(
        "back to prune rules",
        "Esc",
        Scope::Mode(InputMode::PruneInput),
        KeyCode::Esc,
    ),
    key(
        "delete number",
        "Backspace",
        Scope::Mode(InputMode::PruneInput),
        KeyCode::Backspace,
    ),
    key(
        "merge archive",
        "Enter",
        Scope::Mode(InputMode::MergeInput),
        KeyCode::Enter,
    ),
    key(
        "cancel merge",
        "Esc",
        Scope::Mode(InputMode::MergeInput),
        KeyCode::Esc,
    ),
    key(
        "delete path character",
        "Backspace",
        Scope::Mode(InputMode::MergeInput),
        KeyCode::Backspace,
    ),
    key(
        "save to path",
        "Enter",
        Scope::Mode(InputMode::SaveAsInput),
        KeyCode::Enter,
    ),
    ctrl_key(
        "force save to path",
        "Ctrl-S",
        Scope::Mode(InputMode::SaveAsInput),
        KeyCode::Char('s'),
    ),
    ctrl_key(
        "clear path",
        "Ctrl-U",
        Scope::Mode(InputMode::SaveAsInput),
        KeyCode::Char('u'),
    ),
    key(
        "cancel save as",
        "Esc",
        Scope::Mode(InputMode::SaveAsInput),
        KeyCode::Esc,
    ),
    key(
        "delete path character",
        "Backspace",
        Scope::Mode(InputMode::SaveAsInput),
        KeyCode::Backspace,
    ),
    ctrl_key(
        "save edit",
        "Ctrl-S",
        Scope::EditingMultiline,
        KeyCode::Char('s'),
    ),
    ctrl_key(
        "save edit",
        "Ctrl-S",
        Scope::EditingSingleLine,
        KeyCode::Char('s'),
    ),
    key(
        "insert newline",
        "Enter",
        Scope::EditingMultiline,
        KeyCode::Enter,
    ),
    key(
        "save or continue edit",
        "Enter",
        Scope::EditingSingleLine,
        KeyCode::Enter,
    ),
    key(
        "cancel edit",
        "Esc",
        Scope::Mode(InputMode::Editing),
        KeyCode::Esc,
    ),
    key(
        "add property",
        "a",
        Scope::Mode(InputMode::PropertyList),
        KeyCode::Char('a'),
    ),
    key(
        "edit property",
        "e / Enter",
        Scope::PropertySelected,
        KeyCode::Enter,
    ),
    key(
        "delete property",
        "x",
        Scope::PropertySelected,
        KeyCode::Char('x'),
    ),
    key(
        "save settings",
        "s",
        Scope::Mode(InputMode::PropertyList),
        KeyCode::Char('s'),
    ),
    key(
        "close property editor",
        "Esc",
        Scope::Mode(InputMode::PropertyList),
        KeyCode::Esc,
    ),
    key(
        "add group URL",
        "a",
        Scope::Mode(InputMode::GroupEditor),
        KeyCode::Char('a'),
    ),
    key(
        "edit group field or URL",
        "e / Enter",
        Scope::GroupSelected,
        KeyCode::Enter,
    ),
    key(
        "remove group URL",
        "x",
        Scope::GroupUrlSelected,
        KeyCode::Char('x'),
    ),
    key(
        "save group",
        "s",
        Scope::Mode(InputMode::GroupEditor),
        KeyCode::Char('s'),
    ),
    key(
        "close group editor",
        "Esc",
        Scope::Mode(InputMode::GroupEditor),
        KeyCode::Esc,
    ),
    key(
        "close help",
        "Esc / Enter",
        Scope::Mode(InputMode::Help),
        KeyCode::Esc,
    ),
    key(
        "open config item",
        "Enter",
        Scope::Mode(InputMode::ConfigMenu),
        KeyCode::Enter,
    ),
    key(
        "cycle selected theme",
        "t",
        Scope::Mode(InputMode::ConfigMenu),
        KeyCode::Char('t'),
    ),
    key(
        "close config menu",
        "Esc",
        Scope::Mode(InputMode::ConfigMenu),
        KeyCode::Esc,
    ),
];

#[derive(Clone)]
struct Hit {
    command: usize,
    positions: Vec<usize>,
    rank: (u8, usize),
}

impl Explorer {
    pub(super) fn open_palette(&mut self) {
        self.palette_prior_mode = Some(self.mode);
        self.palette_query.clear();
        self.palette_selected = 0;
        self.set_mode(InputMode::CommandPalette);
    }

    fn palette_hits(&self) -> Vec<Hit> {
        let mut hits = Vec::new();
        for (index, command) in COMMANDS.iter().enumerate() {
            if !self.command_available(command.scope) {
                continue;
            }
            let Some(positions) = fuzzy_positions(command.label, &self.palette_query) else {
                continue;
            };
            let rank = if positions.is_empty() {
                (0, 0)
            } else {
                let first = positions[0];
                let last = *positions.last().unwrap_or(&first);
                let tier = if first == 0 {
                    0
                } else if command.label[..first]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric())
                {
                    1
                } else {
                    2
                };
                (tier, last - first)
            };
            hits.push(Hit {
                command: index,
                positions,
                rank,
            });
        }
        hits.sort_by_key(|hit| hit.rank);
        hits
    }

    fn command_available(&self, scope: Scope) -> bool {
        let mode = self.palette_prior_mode.unwrap_or(self.mode);
        match scope {
            Scope::Normal => mode == InputMode::Normal,
            Scope::NormalEditable => {
                mode == InputMode::Normal && self.current_tab() != Tab::Overview
            }
            Scope::NormalSelected => {
                mode == InputMode::Normal
                    && self.current_tab() != Tab::Overview
                    && self.selected().is_some()
            }
            Scope::NormalList => mode == InputMode::Normal && self.current_tab() != Tab::Overview,
            Scope::NormalTab(tab) => mode == InputMode::Normal && self.current_tab() == tab,
            Scope::NormalTabSelected(tab) => {
                mode == InputMode::Normal && self.current_tab() == tab && self.selected().is_some()
            }
            Scope::NormalUndo => mode == InputMode::Normal && !self.undo.is_empty(),
            Scope::Mode(scope_mode) => mode == scope_mode,
            Scope::EditingSingleLine => {
                mode == InputMode::Editing && !self.edit.as_ref().is_some_and(is_multiline_edit)
            }
            Scope::EditingMultiline => {
                mode == InputMode::Editing && self.edit.as_ref().is_some_and(is_multiline_edit)
            }
            Scope::PropertySelected => mode == InputMode::PropertyList && self.prop_list_len() > 0,
            Scope::GroupSelected => mode == InputMode::GroupEditor && self.group_item_count() > 0,
            Scope::GroupUrlSelected => {
                mode == InputMode::GroupEditor
                    && self.group_editor.as_ref().is_some_and(|state| {
                        state.selected >= 4 && state.selected < self.group_item_count()
                    })
            }
        }
    }

    pub(super) fn handle_palette_key(
        &mut self,
        key: KeyEvent,
    ) -> color_eyre::Result<Option<Action>> {
        match key.code {
            KeyCode::Esc => self.close_palette(None)?,
            KeyCode::Enter => {
                let hits = self.palette_hits();
                let command = hits
                    .get(self.palette_selected)
                    .map(|hit| COMMANDS[hit.command]);
                self.close_palette(command)?;
            }
            KeyCode::Down | KeyCode::Char('n') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                let len = self.palette_hits().len();
                if len > 0 {
                    self.palette_selected = (self.palette_selected + 1) % len;
                }
            }
            KeyCode::Up | KeyCode::Char('p') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                let len = self.palette_hits().len();
                if len > 0 {
                    self.palette_selected = self.palette_selected.checked_sub(1).unwrap_or(len - 1);
                }
            }
            KeyCode::Down => {
                let len = self.palette_hits().len();
                if len > 0 {
                    self.palette_selected = (self.palette_selected + 1) % len;
                }
            }
            KeyCode::Up => {
                let len = self.palette_hits().len();
                if len > 0 {
                    self.palette_selected = self.palette_selected.checked_sub(1).unwrap_or(len - 1);
                }
            }
            KeyCode::Backspace => {
                self.palette_query.pop();
                self.palette_selected = 0;
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.palette_query.push(c);
                self.palette_selected = 0;
            }
            _ => {}
        }
        Ok(None)
    }

    fn close_palette(&mut self, command: Option<Command>) -> color_eyre::Result<()> {
        let prior = self.palette_prior_mode.take().unwrap_or(InputMode::Normal);
        self.set_mode(prior);
        if let Some(command) = command {
            match command.dispatch {
                Dispatch::Key(code, modifiers) => {
                    let _ = self.handle_key_event(KeyEvent::new(code, modifiers))?;
                }
                Dispatch::Quit => self.send(Action::Quit),
                Dispatch::Suspend => self.send(Action::Suspend),
            }
        }
        Ok(())
    }

    pub(super) fn handle_palette_paste(&mut self, text: &str) {
        if let Some(paste) = sanitize_paste(text, false, true) {
            self.palette_query.push_str(&paste);
            self.palette_selected = 0;
        }
    }

    pub(super) fn draw_palette(&self, frame: &mut Frame, area: Rect) {
        let theme = self.theme();
        let popup = centered_rect(80, 70, area);
        frame.render_widget(Clear, popup);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.accent))
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .title(" Command Palette ")
            .title_bottom(Line::from(" ↑/↓ navigate · Enter run · Esc cancel ").right_aligned());
        let inner = block.inner(popup);
        frame.render_widget(block, popup);
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(inner);
        let query = truncate(
            &self.palette_query,
            chunks[0].width.saturating_sub(3) as usize,
        );
        frame.render_widget(
            Paragraph::new(format!(" > {query}"))
                .style(Style::default().fg(theme.text).bg(theme.popup_bg)),
            chunks[0],
        );

        let hits = self.palette_hits();
        if hits.is_empty() {
            frame.render_widget(
                Paragraph::new(" No matching commands.")
                    .style(Style::default().fg(theme.muted).bg(theme.popup_bg)),
                chunks[1],
            );
            return;
        }
        let visible = chunks[1].height as usize;
        let selected = self.palette_selected.min(hits.len() - 1);
        let start = if selected >= visible {
            selected + 1 - visible
        } else {
            0
        };
        let lines: Vec<Line<'_>> = hits
            .iter()
            .enumerate()
            .skip(start)
            .take(visible)
            .map(|(index, hit)| {
                let command = COMMANDS[hit.command];
                let is_selected = index == selected;
                let bg = if is_selected {
                    theme.selected_bg
                } else {
                    theme.popup_bg
                };
                let total = usize::from(chunks[1].width);
                let all_keys = command.keys;
                let keys = if Line::raw(all_keys).width() <= total.saturating_sub(12) {
                    all_keys
                } else {
                    all_keys
                        .split(" / ")
                        .find(|key| Line::raw(*key).width() <= total.saturating_sub(8))
                        .unwrap_or("")
                };
                let keys_width = Line::raw(keys).width();
                let label_budget = total.saturating_sub(keys_width + 4);
                let mut label_end = 0;
                let mut label_width = 0;
                for (byte, ch) in command.label.char_indices() {
                    let width = Span::raw(ch.to_string()).width();
                    if label_width + width > label_budget {
                        break;
                    }
                    label_width += width;
                    label_end = byte + ch.len_utf8();
                }
                let label = &command.label[..label_end];
                let mut spans = vec![Span::styled(
                    if is_selected { "▶ " } else { "  " },
                    Style::default().fg(theme.accent).bg(bg),
                )];
                let mut cursor = 0;
                for &position in &hit.positions {
                    if position < cursor
                        || position >= label_end
                        || !label.is_char_boundary(position)
                    {
                        continue;
                    }
                    if cursor < position {
                        spans.push(Span::styled(
                            &label[cursor..position],
                            Style::default().fg(theme.text).bg(bg),
                        ));
                    }
                    let end = position
                        + label[position..]
                            .chars()
                            .next()
                            .map(char::len_utf8)
                            .unwrap_or(0);
                    if end <= label.len() {
                        spans.push(Span::styled(
                            &label[position..end],
                            Style::default()
                                .fg(theme.success)
                                .bg(bg)
                                .add_modifier(Modifier::BOLD),
                        ));
                        cursor = end;
                    }
                }
                if cursor < label.len() {
                    spans.push(Span::styled(
                        &label[cursor..],
                        Style::default().fg(theme.text).bg(bg),
                    ));
                }
                let truncated = label_end < command.label.len();
                if truncated {
                    spans.push(Span::styled("…", Style::default().fg(theme.text).bg(bg)));
                }
                if !keys.is_empty() {
                    let shown_width = label_width + usize::from(truncated);
                    let padding = label_budget.saturating_sub(shown_width);
                    if padding > 0 {
                        spans.push(Span::raw(" ".repeat(padding)));
                    }
                    spans.push(Span::raw(" "));
                    spans.push(Span::styled(keys, Style::default().fg(theme.muted).bg(bg)));
                }
                Line::from(spans)
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), chunks[1]);
    }
}

fn is_multiline_edit(edit: &EditState) -> bool {
    matches!(
        edit.kind,
        EditKind::Playlist | EditKind::VideoJson | EditKind::ChannelJson
    )
}

fn fuzzy_positions(label: &str, query: &str) -> Option<Vec<usize>> {
    if query.is_empty() {
        return Some(Vec::new());
    }
    let wanted: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let mut next = 0;
    let mut positions = Vec::new();
    for (byte, ch) in label.char_indices() {
        for lowered in ch.to_lowercase() {
            if wanted.get(next) == Some(&lowered) {
                positions.push(byte);
                next += 1;
                if next == wanted.len() {
                    return Some(positions);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn open_on_subscriptions() -> Explorer {
        let tab_index = Tab::ALL
            .iter()
            .position(|tab| *tab == Tab::Subscriptions)
            .unwrap();
        let mut explorer = Explorer {
            archive: ExportArchive {
                subscriptions: vec!["https://example.test/feed".into()],
                ..Default::default()
            },
            tab_index,
            ..Default::default()
        };
        explorer.reset_list();
        explorer
    }

    fn hit_labels(explorer: &Explorer) -> Vec<&'static str> {
        explorer
            .palette_hits()
            .iter()
            .map(|hit| COMMANDS[hit.command].label)
            .collect()
    }

    #[test]
    fn fuzzy_matching_is_case_insensitive_and_subsequence_based() {
        assert_eq!(fuzzy_positions("Save Archive", "sva"), Some(vec![0, 2, 5]));
        assert_eq!(fuzzy_positions("Save Archive", "SVA"), Some(vec![0, 2, 5]));
        assert_eq!(fuzzy_positions("Save Archive", "zzz"), None);
    }

    #[test]
    fn label_start_matches_rank_before_word_and_mid_word_matches() {
        let mut explorer = open_on_subscriptions();
        explorer.palette_query = "s".into();
        let labels = hit_labels(&explorer);
        assert_eq!(labels.first(), Some(&"scroll detail down"));
        assert!(labels.contains(&"save archive"));
        assert!(
            labels
                .iter()
                .position(|label| *label == "save archive")
                .unwrap()
                < labels
                    .iter()
                    .position(|label| *label == "cycle sort order")
                    .unwrap()
        );
    }

    #[test]
    fn commands_follow_section_and_selection_context() {
        let mut explorer = open_on_subscriptions();
        explorer.open_palette();
        let labels = hit_labels(&explorer);
        assert!(labels.contains(&"remove duplicate URLs"));
        assert!(!labels.contains(&"prune history"));
        assert!(labels.contains(&"edit selected item"));

        explorer.list_state.select(None);
        let labels = hit_labels(&explorer);
        assert!(!labels.contains(&"edit selected item"));
        assert!(!labels.contains(&"delete selected item"));
    }

    #[test]
    fn no_matches_have_an_empty_result_set() {
        let mut explorer = open_on_subscriptions();
        explorer.open_palette();
        explorer.palette_query = "no-such-command-xyz".into();
        assert!(explorer.palette_hits().is_empty());
    }

    #[test]
    fn cancel_restores_the_previous_mode_and_view_state() {
        let mut explorer = open_on_subscriptions();
        explorer.list_state.select(Some(0));
        explorer.filters[explorer.tab_index] = "example".into();
        explorer.mode = InputMode::Filter;
        explorer.open_palette();
        explorer.palette_query = "add".into();
        explorer.close_palette(None).unwrap();
        assert_eq!(explorer.mode, InputMode::Filter);
        assert_eq!(explorer.current_tab(), Tab::Subscriptions);
        assert_eq!(explorer.list_state.selected(), Some(0));
        assert_eq!(explorer.filter(), "example");
        assert!(!explorer.dirty);
    }

    #[test]
    fn choosing_a_command_reuses_normal_key_handling() {
        let mut explorer = open_on_subscriptions();
        explorer.open_palette();
        explorer.palette_query = "add item".into();
        let hits = explorer.palette_hits();
        explorer.palette_selected = hits
            .iter()
            .position(|hit| COMMANDS[hit.command].label == "add item")
            .unwrap();
        explorer
            .close_palette(Some(COMMANDS[hits[explorer.palette_selected].command]))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::Editing);
        assert!(explorer.edit.as_ref().is_some_and(|edit| edit.is_new));
    }

    #[test]
    fn modal_commands_do_not_bypass_delete_confirmation() {
        let mut explorer = open_on_subscriptions();
        explorer.mode = InputMode::ConfirmDelete;
        explorer.pending_delete = Some(super::super::DeleteTarget::Item);
        explorer.open_palette();
        explorer.palette_query = "confirm delete".into();
        let hits = explorer.palette_hits();
        let selected = hits
            .iter()
            .position(|hit| COMMANDS[hit.command].label == "confirm delete")
            .unwrap();
        let command = COMMANDS[hits[selected].command];
        explorer.close_palette(Some(command)).unwrap();
        assert_eq!(explorer.mode, InputMode::Normal);
        assert!(explorer.archive.subscriptions.is_empty());
        assert!(explorer.dirty);
    }

    #[test]
    fn shortcuts_open_from_normal_and_modal_modes() {
        let mut explorer = open_on_subscriptions();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char(':'), KeyModifiers::SHIFT))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::CommandPalette);
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::Normal);

        explorer.mode = InputMode::Filter;
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::CommandPalette);
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::Filter);
    }

    #[test]
    fn palette_overlay_renders_in_narrow_terminals() {
        let mut explorer = open_on_subscriptions();
        explorer.open_palette();
        let mut terminal = Terminal::new(TestBackend::new(24, 8)).unwrap();
        terminal
            .draw(|frame| explorer.draw(frame, frame.area()).unwrap())
            .unwrap();
        let buffer = terminal.backend().buffer();
        let rendered = (0..buffer.area.height)
            .flat_map(|y| (0..buffer.area.width).map(move |x| buffer[(x, y)].symbol()))
            .collect::<Vec<_>>()
            .join("");
        assert!(rendered.contains("Command"));
    }

    #[test]
    fn key_hints_align_to_the_right_edge() {
        let mut explorer = open_on_subscriptions();
        explorer.open_palette();
        explorer.palette_query = "save".into();
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        terminal
            .draw(|frame| explorer.draw(frame, frame.area()).unwrap())
            .unwrap();
        let buffer = terminal.backend().buffer();
        let rows: Vec<String> = (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<Vec<_>>()
                    .join("")
            })
            .collect();
        let archive = rows
            .iter()
            .find(|row| row.contains("save archive"))
            .unwrap();
        let forced = rows
            .iter()
            .find(|row| row.contains("save with unparsed data"))
            .unwrap();
        let archive_label_end = archive.find("save archive").unwrap() + "save archive".len();
        let archive_hint = archive_label_end + archive[archive_label_end..].find('s').unwrap();
        let forced_hint = forced.find("Ctrl-S").unwrap();
        let archive_hint_end = Line::raw(&archive[..archive_hint]).width() + Line::raw("s").width();
        let forced_hint_end =
            Line::raw(&forced[..forced_hint]).width() + Line::raw("Ctrl-S").width();
        assert_eq!(archive_hint_end, forced_hint_end);
    }
}
