use super::groups::group_detail_text;
use super::helpers::*;
use super::*;

impl Explorer {
    // ---- Detail & overview ----

    pub(super) fn detail_text(&self) -> Text<'static> {
        let theme = self.theme();
        let Some(i) = self.selected() else {
            return Text::from("No selection. Use 'a' to add an item.");
        };
        match self.current_tab() {
            Tab::Overview => Text::from(""),
            Tab::Settings => {
                let keys = self.settings_keys();
                if let Some(key) = keys.get(i) {
                    let val = self
                        .archive
                        .settings
                        .as_ref()
                        .and_then(|s| s.to_property_map().get(key).cloned());
                    let mut lines = vec![
                        Line::from(vec![
                            Span::styled("Property: ", Style::default().fg(theme.title)),
                            Span::raw(key.clone()),
                        ]),
                        Line::from(""),
                        Line::from(Span::styled("Value:", Style::default().fg(theme.title))),
                    ];
                    let body = match val {
                        Some(v) => serde_json::to_string_pretty(&v)
                            .unwrap_or_else(|_| format_setting_value(&v)),
                        None => "(not set)".to_string(),
                    };
                    for l in body.lines() {
                        lines.push(Line::from(l.to_string()));
                    }
                    Text::from(lines)
                } else {
                    Text::from("(none)")
                }
            }
            Tab::Subscriptions => self
                .archive
                .subscriptions
                .get(i)
                .cloned()
                .map(Text::from)
                .unwrap_or_else(|| Text::from("(none)")),
            Tab::Groups => self
                .archive
                .subscription_groups
                .get(i)
                .map(|g| group_detail_text(g, theme))
                .unwrap_or_else(|| Text::from("(none)")),
            Tab::History => self
                .archive
                .history
                .get(i)
                .map(|h| {
                    Text::from(vec![
                        Line::from(vec![
                            Span::styled("Title: ", Style::default().fg(theme.title)),
                            Span::raw(if h.title.is_empty() {
                                "(empty)".into()
                            } else {
                                h.title.clone()
                            }),
                        ]),
                        Line::from(vec![
                            Span::styled("URL: ", Style::default().fg(theme.title)),
                            Span::raw(h.url.clone()),
                        ]),
                        Line::from(vec![
                            Span::styled("Datetime: ", Style::default().fg(theme.title)),
                            Span::raw(format!("{} (unix)", h.datetime)),
                        ]),
                        Line::from(vec![
                            Span::styled("Position: ", Style::default().fg(theme.title)),
                            Span::raw(format!("{} s", h.position)),
                        ]),
                        Line::from(""),
                        Line::from(vec![
                            Span::styled("Raw: ", Style::default().fg(theme.muted)),
                            Span::raw(h.to_raw()),
                        ]),
                    ])
                })
                .unwrap_or_else(|| Text::from("(none)")),
            Tab::Playlists => self
                .archive
                .playlists
                .get(i)
                .cloned()
                .map(Text::from)
                .unwrap_or_else(|| Text::from("(none)")),
            Tab::Plugins => {
                let keys = self.plugin_keys();
                if let Some(k) = keys.get(i) {
                    let url = self.archive.plugins.get(k).cloned().unwrap_or_default();
                    let settings_count = self
                        .archive
                        .plugin_settings
                        .get(k)
                        .map(|m| m.len())
                        .unwrap_or(0);
                    let settings = self
                        .archive
                        .plugin_settings
                        .get(k)
                        .and_then(|v| serde_json::to_string_pretty(v).ok())
                        .unwrap_or_else(|| "{}".into());
                    let mut lines = vec![
                        Line::from(vec![
                            Span::styled("ID: ", Style::default().fg(theme.title)),
                            Span::raw(k.clone()),
                        ]),
                        Line::from(vec![
                            Span::styled("Config URL: ", Style::default().fg(theme.title)),
                            Span::raw(url),
                        ]),
                        Line::from(vec![
                            Span::styled("Settings: ", Style::default().fg(theme.title)),
                            Span::raw(format!(
                                "{settings_count} properties (press 'p' to edit properties)"
                            )),
                        ]),
                        Line::from(""),
                        Line::from(Span::styled(
                            "Plugin settings values:",
                            Style::default().fg(theme.accent),
                        )),
                    ];
                    for l in settings.lines() {
                        lines.push(Line::from(l.to_string()));
                    }
                    Text::from(lines)
                } else {
                    Text::from("(none)")
                }
            }
            Tab::Videos => self
                .archive
                .cache_videos
                .get(i)
                .and_then(|v| serde_json::to_string_pretty(v).ok())
                .map(Text::from)
                .unwrap_or_else(|| Text::from("(none)")),
            Tab::Channels => self
                .archive
                .cache_channels
                .get(i)
                .and_then(|v| serde_json::to_string_pretty(v).ok())
                .map(Text::from)
                .unwrap_or_else(|| Text::from("(none)")),
        }
    }

    pub(super) fn overview_text(&self) -> Text<'static> {
        let theme = self.theme();
        let a = &self.archive;
        let version = a
            .export_info
            .as_ref()
            .map(|e| e.version.clone())
            .unwrap_or_else(|| "unknown".into());
        let settings_count = self.settings_keys().len();
        let unparsed = a.unparsed_count();
        let mut lines = vec![
            Line::from(Span::styled(
                "Export summary",
                Style::default()
                    .fg(theme.title)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(format!("  File:        {}", self.path.display())),
            Line::from(format!("  Version:     {version}")),
            Line::from(format!(
                "  Modified:    {}",
                if self.dirty { "yes (unsaved)" } else { "no" }
            )),
            Line::from(""),
            Line::from(Span::styled(
                "Contents",
                Style::default()
                    .fg(theme.title)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(format!("  Settings properties: {}", settings_count)),
            Line::from(format!("  Subscriptions:       {}", a.subscriptions.len())),
            Line::from(format!(
                "  Subscription groups: {}",
                a.subscription_groups.len()
            )),
            Line::from(format!("  History entries:     {}", a.history.len())),
            Line::from(format!("  Playlists:           {}", a.playlists.len())),
            Line::from(format!("  Plugins:             {}", a.plugins.len())),
            Line::from(format!("  Cached videos:       {}", a.cache_videos.len())),
            Line::from(format!("  Cached channels:     {}", a.cache_channels.len())),
            Line::from(format!("  Watch later:         {}", a.watch_later.len())),
            Line::from(format!("  Unparsed items:      {unparsed} (kept as-is)")),
            Line::from(""),
            Line::from(Span::styled(
                "Tips",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from("  Use h/l, ←/→ or Tab to switch sections."),
            Line::from("  Press 'a' to add, 'e'/Enter to edit, 'x' to delete items."),
            Line::from("  Settings tab: add/edit/remove config properties by name and value."),
            Line::from(
                "  Groups tab: 'a' creates a group, 'e'/Enter opens group editor to manage name and URLs.",
            ),
            Line::from(
                "  Plugins tab: 'e' edits plugin URL, 'p' opens plugin settings properties.",
            ),
            Line::from("  Press 's' to save changes back to the zip, 'r' to reload."),
            Line::from("  Multiline/JSON editors use Ctrl+S to save; single-line use Enter."),
        ];
        if !a.load_warnings.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Load warnings",
                Style::default()
                    .fg(theme.error)
                    .add_modifier(Modifier::BOLD),
            )));
            for warning in &a.load_warnings {
                lines.push(Line::from(format!("  {warning}")));
            }
            lines.push(Line::from(
                "  's' is blocked while these exist; press Ctrl-S to save anyway.",
            ));
        }
        Text::from(lines)
    }

    pub(super) fn draw_banner(&self, frame: &mut Frame, area: Rect, theme: Theme) {
        // Kept for the theme palette's `banner`/`accent_alt` fields; the art
        // itself is drawn in the title colour.
        let colors = [theme.banner, theme.accent_alt, theme.title];
        let banner_width = BANNER
            .iter()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(0) as u16;
        let width = banner_width.min(area.width);
        let height = (BANNER.len() as u16).min(area.height);
        let x = area.x + area.width.saturating_sub(width) / 2;
        let y = area.y + area.height.saturating_sub(height) / 2;

        for (i, raw) in BANNER.iter().take(height as usize).enumerate() {
            let rect = Rect {
                x,
                y: y + i as u16,
                width,
                height: 1,
            };

            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate(raw, width as usize),
                    Style::default().fg(colors[2]).add_modifier(Modifier::BOLD),
                ))),
                rect,
            );
        }
    }

    pub(super) fn help_text(&self) -> Text<'static> {
        let theme = self.theme();
        let heading = |text: &'static str| {
            Line::from(Span::styled(
                text,
                Style::default()
                    .fg(theme.title)
                    .add_modifier(Modifier::BOLD),
            ))
        };
        let row = |keys: &str, description: &str| {
            Line::from(vec![
                Span::styled(
                    format!("{keys:<18}"),
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(description.to_string()),
            ])
        };

        let lines = vec![
            heading("GLOBAL"),
            row("h/l, ←/→, Tab", "switch section"),
            row("j/k, ↑/↓", "move selection / scroll detail"),
            row("Mouse wheel", "scroll the pane under the pointer"),
            row("/", "incremental filter on the current tab"),
            row("a / e / x", "add / edit / delete item"),
            row("u", "undo the last change (last 20 edits)"),
            row("o / d", "cycle sort order / remove duplicate URLs"),
            row(
                "m",
                "merge subscriptions, playlists, and groups from another export",
            ),
            row("R", "rebuild video/channel caches and drop orphans"),
            row("p", "plugin settings (Plugins) or prune menu (History)"),
            row(
                "s / S / Ctrl-S / r",
                "save / save as / save with unparsed data / reload (confirms if dirty)",
            ),
            row("c", "config menu (theme and property editors)"),
            row("t", "cycle color theme"),
            row(
                ": / Ctrl-P",
                "search commands valid in this section or modal",
            ),
            row("? / F1", "show this help"),
            row("q / Ctrl-C", "quit (confirms if dirty)"),
            Line::from(""),
            heading("SECTIONS"),
            row("Settings", "properties open in the shared property editor"),
            row("Plugins", "press p to edit the selected plugin's settings"),
            row("Groups", "press e/Enter to edit name and URLs"),
            row("Overview", "read-only archive summary"),
            Line::from(""),
            heading("MODALS"),
            row("Enter", "confirm / next field / single-line save"),
            row("Ctrl-S", "save multiline and JSON editors"),
            row("Paste", "insert text into the active text field"),
            row("Esc", "cancel edit or close overlay"),
            row("y / n", "confirm or cancel delete"),
            Line::from(""),
            Line::from(Span::styled(
                "Configured keybindings apply only in Normal mode; modal keys are handled by the UI.",
                Style::default().fg(theme.muted),
            )),
        ];
        Text::from(lines)
    }

    pub(super) fn config_detail_text(&self) -> Text<'static> {
        let theme = self.theme();
        match self.config_menu_item() {
            ConfigMenuItem::Theme => Text::from(vec![
                Line::from(Span::styled(
                    theme.name.label(),
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::raw("Accent   "),
                    Span::styled("████", Style::default().fg(theme.accent)),
                ]),
                Line::from(vec![
                    Span::raw("Heading  "),
                    Span::styled("████", Style::default().fg(theme.title)),
                ]),
                Line::from(vec![
                    Span::raw("Border   "),
                    Span::styled("████", Style::default().fg(theme.border)),
                ]),
                Line::from(""),
                Line::from("←/→ or 1-9 pick a theme; t cycles from any section."),
                Line::from(""),
                Line::from("Omarchy themes load from ~/.config/omarchy/themes."),
                Line::from("Set theme = \"omarchy\" to follow the desktop."),
            ]),
            ConfigMenuItem::ArchiveSettings => Text::from(vec![
                Line::from("Settings stored inside the export zip."),
                Line::from(""),
                Line::from("Enter opens the shared property editor."),
                Line::from("Use a / e / x to add, edit, or remove properties."),
                Line::from("Press s in the main view to save the archive."),
            ]),
            ConfigMenuItem::PluginSettings => Text::from(vec![
                Line::from("Settings for the currently selected plugin."),
                Line::from(""),
                Line::from("Enter opens the same property editor used by"),
                Line::from("archive settings, with the plugin as target."),
            ]),
            ConfigMenuItem::Paths => Text::from(vec![
                Line::from(vec![
                    Span::styled("Config: ", Style::default().fg(theme.title)),
                    Span::raw(crate::config::get_config_dir().display().to_string()),
                ]),
                Line::from(vec![
                    Span::styled("Data:   ", Style::default().fg(theme.title)),
                    Span::raw(crate::config::get_data_dir().display().to_string()),
                ]),
                Line::from(""),
                Line::from("Set GRAYJAY_EXPORT_TUI_CONFIG / _DATA to override."),
            ]),
        }
    }

    pub(super) fn draw_help(&mut self, frame: &mut Frame, area: Rect) {
        let theme = self.theme();
        let popup = centered_rect(80, 70, area);
        frame.render_widget(Clear, popup);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.accent))
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .title(" Help ")
            .title_bottom(Line::from(" Esc close · j/k scroll ").right_aligned());
        let inner = block.inner(popup);
        self.mouse_regions.help = Some(inner);
        frame.render_widget(block, popup);
        let help = Paragraph::new(self.help_text())
            .wrap(Wrap { trim: false })
            .scroll((self.help_scroll, 0));
        frame.render_widget(help, inner);
    }

    pub(super) fn draw_config_menu(&self, frame: &mut Frame, area: Rect) {
        let theme = self.theme();
        let popup = centered_rect(80, 70, area);
        frame.render_widget(Clear, popup);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.accent))
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .title(" Config ")
            .title_bottom(Line::from(" ↑/↓ select · Enter open · Esc close ").right_aligned());
        let inner = block.inner(popup);
        frame.render_widget(block, popup);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(0), Constraint::Length(1)])
            .split(inner);
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
            .split(chunks[0]);

        let items: Vec<ListItem> = ConfigMenuItem::ALL
            .iter()
            .map(|item| {
                let value = match item {
                    ConfigMenuItem::Theme => self.theme_name.label().to_string(),
                    ConfigMenuItem::ArchiveSettings => {
                        format!("{} properties", self.settings_keys().len())
                    }
                    ConfigMenuItem::PluginSettings => {
                        format!("{} plugins", self.archive.plugins.len())
                    }
                    ConfigMenuItem::Paths => "config / data".to_string(),
                };
                ListItem::new(format!("{:<20} {}", item.label(), truncate(&value, 30)))
            })
            .collect();
        let mut list_state = ListState::default();
        list_state.select(Some(self.config_menu_selected));
        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme.border))
                    .title(" Options "),
            )
            .highlight_style(
                Style::default()
                    .fg(theme.text)
                    .bg(theme.selected_bg)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▶ ");
        frame.render_stateful_widget(list, body[0], &mut list_state);

        let detail = Paragraph::new(self.config_detail_text())
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme.border))
                    .title(" Details "),
            )
            .wrap(Wrap { trim: false });
        frame.render_widget(detail, body[1]);

        let hint = Paragraph::new(Line::from(Span::styled(
            " ←/→ theme  a/e/x property editors  t cycle theme ",
            Style::default().fg(theme.muted),
        )));
        frame.render_widget(hint, chunks[1]);
    }

    pub(super) fn draw_editor(&self, f: &mut Frame, area: Rect) {
        let theme = self.theme();
        let Some(edit) = &self.edit else {
            return;
        };
        let popup_area = centered_rect(80, 70, area);
        f.render_widget(Clear, popup_area);
        let bottom_hint = if matches!(
            edit.kind,
            EditKind::Playlist | EditKind::VideoJson | EditKind::ChannelJson
        ) {
            " Ctrl+S save  Esc cancel "
        } else {
            " Enter save/next  Esc cancel (Ctrl+S also saves) "
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(format!(" {} ", edit.prompt))
            .title_bottom(Line::from(bottom_hint).right_aligned())
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .border_style(Style::default().fg(theme.accent));
        let inner = block.inner(popup_area);
        f.render_widget(block, popup_area);

        let mut display = edit.buffer.clone();
        display.push('█');
        let p = Paragraph::new(display)
            .wrap(Wrap { trim: false })
            .style(Style::default().fg(theme.text));
        f.render_widget(p, inner);
    }

    pub(super) fn draw_confirm(&self, f: &mut Frame, area: Rect) {
        let theme = self.theme();
        let popup = centered_rect(80, 20, area);
        f.render_widget(Clear, popup);
        let msg = match self.pending_delete {
            Some(DeleteTarget::Property) => {
                "Delete selected property?\n\n[y] Yes    [n/Esc] No".to_string()
            }
            Some(DeleteTarget::GroupUrl) => {
                "Remove selected URL from group?\n\n[y] Yes    [n/Esc] No".to_string()
            }
            Some(DeleteTarget::CacheOrphans { videos, channels }) => format!(
                "Rebuild caches and drop\n{videos} orphan video(s) and {channels} orphan channel(s)?\n\n[y] Yes    [n/Esc] No"
            ),
            _ => "Delete selected item?\n\n[y] Yes    [n/Esc] No".to_string(),
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Confirm Delete ")
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .border_style(Style::default().fg(theme.accent));
        let text = Paragraph::new(msg)
            .block(block)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false });
        f.render_widget(text, popup);
    }

    pub(super) fn draw_confirm_external(&self, f: &mut Frame, area: Rect) {
        let theme = self.theme();
        let popup = centered_rect(80, 26, area);
        f.render_widget(Clear, popup);
        let name = self
            .pending_external
            .as_ref()
            .and_then(|pending| pending.path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("The archive");
        let msg = format!(
            "{name} changed on disk since it was loaded or last saved.\n\n[y] Overwrite    [r] Reload from disk    [n/Esc] Keep editing"
        );
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Archive Changed ")
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .border_style(Style::default().fg(theme.error));
        let text = Paragraph::new(msg)
            .block(block)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false });
        f.render_widget(text, popup);
    }

    pub(super) fn draw_confirm_discard(&self, f: &mut Frame, area: Rect) {
        let theme = self.theme();
        let popup = centered_rect(80, 24, area);
        f.render_widget(Clear, popup);
        let (title, msg) = match self.pending_discard {
            Some(DiscardTarget::Reload) => (
                " Confirm Reload ",
                "Reload from disk and discard unsaved changes?\n\n[y] Yes    [n/Esc] No",
            ),
            _ => (
                " Confirm Quit ",
                "Quit without saving unsaved changes?\n\n[y] Yes    [n/Esc] No",
            ),
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .border_style(Style::default().fg(theme.accent));
        let text = Paragraph::new(msg)
            .block(block)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false });
        f.render_widget(text, popup);
    }

    pub(super) fn draw_prune_menu(&self, f: &mut Frame, area: Rect) {
        let theme = self.theme();
        let popup = centered_rect(64, 28, area);
        f.render_widget(Clear, popup);

        let mut lines = Vec::new();
        for (index, mode) in PruneMode::ALL.iter().enumerate() {
            let selected = index == self.prune_selected;
            let marker = if selected { "▶ " } else { "  " };
            let style = if selected {
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.text)
            };
            lines.push(Line::from(Span::styled(
                format!("{marker}{}", mode.label()),
                style,
            )));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "j/k select · Enter choose · Esc cancel",
            Style::default().fg(theme.muted),
        )));

        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Prune history ")
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .border_style(Style::default().fg(theme.accent));
        let text = Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false });
        f.render_widget(text, popup);
    }

    pub(super) fn draw_prune_input(&self, f: &mut Frame, area: Rect) {
        let theme = self.theme();
        let Some(prune) = &self.prune else {
            return;
        };
        let popup = centered_rect(70, 22, area);
        f.render_widget(Clear, popup);
        let prompt = match prune.mode {
            PruneMode::OlderThanDays => "Delete history older than how many days?",
            PruneMode::KeepLast => "Keep how many newest history entries?",
        };
        let lines = vec![
            Line::from(Span::styled(prompt, Style::default().fg(theme.title))),
            Line::from(""),
            Line::from(vec![
                Span::raw("> "),
                Span::styled(prune.buffer.clone(), Style::default().fg(theme.accent)),
                Span::styled("▌", Style::default().fg(theme.accent)),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "Type a number · Enter next · Esc back",
                Style::default().fg(theme.muted),
            )),
        ];
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Prune history ")
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .border_style(Style::default().fg(theme.accent));
        let text = Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false });
        f.render_widget(text, popup);
    }

    pub(super) fn draw_path_prompt(
        &self,
        f: &mut Frame,
        area: Rect,
        title: &str,
        prompt: &str,
        buffer: &str,
        hint: &str,
    ) {
        let theme = self.theme();
        let popup = centered_rect(74, 22, area);
        f.render_widget(Clear, popup);
        let lines = vec![
            Line::from(Span::styled(
                prompt.to_string(),
                Style::default().fg(theme.title),
            )),
            Line::from(""),
            Line::from(vec![
                Span::raw("> "),
                Span::styled(buffer.to_string(), Style::default().fg(theme.accent)),
                Span::styled("▌", Style::default().fg(theme.accent)),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                hint.to_string(),
                Style::default().fg(theme.muted),
            )),
        ];
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title.to_string())
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .border_style(Style::default().fg(theme.accent));
        let text = Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false });
        f.render_widget(text, popup);
    }

    pub(super) fn draw_merge_input(&self, f: &mut Frame, area: Rect) {
        self.draw_path_prompt(
            f,
            area,
            " Merge export ",
            "Merge subscriptions, playlists, and groups from:",
            &self.merge_buffer,
            "Type a .zip/.ezip path (~ allowed) · Enter merge · Esc cancel",
        );
    }

    pub(super) fn draw_save_as_input(&self, f: &mut Frame, area: Rect) {
        self.draw_path_prompt(
            f,
            area,
            " Save as ",
            "Write the archive to:",
            &self.save_as_buffer,
            "Type a .zip/.ezip path (~ allowed) · Enter save · Ctrl-U clear · Esc cancel",
        );
    }

    pub(super) fn draw_filter(&self, f: &mut Frame, area: Rect) {
        let theme = self.theme();
        let popup = centered_rect(70, 15, area);
        f.render_widget(Clear, popup);
        let text = Paragraph::new(Line::from(vec![
            Span::styled("Filter: ", Style::default().fg(theme.title)),
            Span::raw(self.filter().to_string()),
            Span::styled("▌", Style::default().fg(theme.accent)),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Filter ")
                .style(Style::default().bg(theme.popup_bg).fg(theme.text))
                .border_style(Style::default().fg(theme.accent)),
        );
        f.render_widget(text, popup);
    }
}
