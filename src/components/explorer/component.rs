use super::helpers::*;
use super::*;

impl Component for Explorer {
    fn register_action_handler(&mut self, tx: UnboundedSender<Action>) -> color_eyre::Result<()> {
        self.command_tx = Some(tx);
        Ok(())
    }

    fn register_config_handler(&mut self, config: Config) -> color_eyre::Result<()> {
        self.theme_name = config.theme_name();
        self.config = config;
        Ok(())
    }

    fn can_quit(&self) -> bool {
        !self.dirty
    }

    fn handle_events(&mut self, event: Option<Event>) -> color_eyre::Result<Option<Action>> {
        match event {
            Some(Event::Key(key)) => self.handle_key_event(key),
            Some(Event::Mouse(mouse)) => {
                self.handle_mouse_wheel(mouse);
                Ok(None)
            }
            Some(Event::Paste(text)) => {
                self.handle_paste(&text);
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    fn handle_key_event(&mut self, key: KeyEvent) -> color_eyre::Result<Option<Action>> {
        if self.mode != InputMode::CommandPalette
            && ((key.code == KeyCode::Char('p') && key.modifiers.contains(KeyModifiers::CONTROL))
                || (self.mode == InputMode::Normal
                    && key.code == KeyCode::Char(':')
                    && !key.modifiers.contains(KeyModifiers::CONTROL)))
        {
            self.open_palette();
            return Ok(None);
        }
        if self.mode == InputMode::CommandPalette {
            return self.handle_palette_key(key);
        }
        match self.mode {
            InputMode::Editing => {
                self.handle_edit_key(key);
                return Ok(None);
            }
            InputMode::ConfirmDelete => {
                match key.code {
                    KeyCode::Char('y') | KeyCode::Char('Y') => match self.pending_delete {
                        Some(DeleteTarget::Property) => self.apply_delete_prop(),
                        Some(DeleteTarget::GroupUrl) => self.apply_delete_group_url(),
                        Some(DeleteTarget::Duplicates) => self.apply_dedupe(),
                        Some(DeleteTarget::HistoryPrune { mode, value }) => {
                            self.apply_history_prune(mode, value);
                        }
                        Some(DeleteTarget::CacheOrphans { .. }) => self.apply_cache_rebuild(),
                        _ => self.apply_delete(),
                    },
                    KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                        match self.pending_delete {
                            Some(DeleteTarget::Property) => {
                                self.pending_delete = None;
                                self.set_mode(InputMode::PropertyList);
                                self.set_status("Delete cancelled.");
                            }
                            Some(DeleteTarget::GroupUrl) => {
                                self.pending_delete = None;
                                self.set_mode(InputMode::GroupEditor);
                                self.set_status("Delete cancelled.");
                            }
                            _ => {
                                self.pending_delete = None;
                                self.set_mode(InputMode::Normal);
                                self.set_status("Delete cancelled.");
                            }
                        }
                    }
                    _ => {}
                }
                return Ok(None);
            }
            InputMode::ConfirmDiscard => {
                match key.code {
                    KeyCode::Char('y') | KeyCode::Char('Y') => self.confirm_discard(),
                    KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                        self.pending_discard = None;
                        self.set_mode(InputMode::Normal);
                        self.set_status("Discard cancelled.");
                    }
                    _ => {}
                }
                return Ok(None);
            }
            InputMode::ConfirmExternalChange => {
                self.handle_external_change_key(key);
                return Ok(None);
            }
            InputMode::Filter => {
                self.handle_filter_key(key);
                return Ok(None);
            }
            InputMode::PruneMenu => {
                self.handle_prune_menu_key(key);
                return Ok(None);
            }
            InputMode::PruneInput => {
                self.handle_prune_input_key(key);
                return Ok(None);
            }
            InputMode::MergeInput => {
                self.handle_merge_key(key);
                return Ok(None);
            }
            InputMode::SaveAsInput => {
                self.handle_save_as_key(key);
                return Ok(None);
            }
            InputMode::PropertyList => {
                self.handle_property_list_key(key);
                return Ok(None);
            }
            InputMode::GroupEditor => {
                self.handle_group_editor_key(key);
                return Ok(None);
            }
            InputMode::Help => {
                self.handle_help_key(key);
                return Ok(None);
            }
            InputMode::ConfigMenu => {
                self.handle_config_menu_key(key);
                return Ok(None);
            }
            InputMode::Normal | InputMode::CommandPalette => {}
        }

        match key.code {
            KeyCode::Char('?') | KeyCode::F(1) => {
                self.help_scroll = 0;
                self.set_mode(InputMode::Help);
                self.set_status("Help: ↑/↓ or j/k scroll, Esc close.");
            }
            KeyCode::Char('c') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.config_menu_selected = 0;
                self.set_mode(InputMode::ConfigMenu);
                self.set_status("Config: ↑/↓ select, ←/→ theme, Enter open, Esc close.");
            }
            KeyCode::Char('t') => self.cycle_theme(),
            KeyCode::Char('/') => {
                if self.current_tab() == Tab::Overview {
                    self.set_status("Overview has no list to filter.");
                } else {
                    self.set_mode(InputMode::Filter);
                    self.set_status("Filter: type to narrow, Enter apply, Esc clear.");
                }
            }
            KeyCode::Char('l') | KeyCode::Right | KeyCode::Tab => {
                self.tab_index = (self.tab_index + 1) % Tab::ALL.len();
                self.reset_list();
            }
            KeyCode::Char('h') | KeyCode::Left | KeyCode::BackTab => {
                if self.tab_index == 0 {
                    self.tab_index = Tab::ALL.len() - 1;
                } else {
                    self.tab_index -= 1;
                }
                self.reset_list();
            }
            KeyCode::Char('j') => self.move_down(),
            KeyCode::Char('k') => self.move_up(),
            KeyCode::Down => self.detail_scroll = self.detail_scroll.saturating_add(1),
            KeyCode::Up => self.detail_scroll = self.detail_scroll.saturating_sub(1),
            KeyCode::PageDown => {
                for _ in 0..10 {
                    self.move_down();
                }
            }
            KeyCode::PageUp => {
                for _ in 0..10 {
                    self.move_up();
                }
            }
            KeyCode::Char('g') | KeyCode::Home => {
                if self.list_len() > 0 {
                    self.list_state.select(Some(0));
                    self.detail_scroll = 0;
                }
            }
            KeyCode::Char('G') | KeyCode::End => {
                let len = self.list_len();
                if len > 0 {
                    self.list_state.select(Some(len - 1));
                    self.detail_scroll = 0;
                }
            }
            KeyCode::Char('a') => self.start_add(),
            KeyCode::Char('e') | KeyCode::Enter => {
                if self.current_tab() != Tab::Overview {
                    self.start_edit();
                }
            }
            KeyCode::Char('x') | KeyCode::Delete => self.start_delete(),
            KeyCode::Char('u') => self.undo(),
            KeyCode::Char('o') => self.cycle_sort(),
            KeyCode::Char('d') => self.start_dedupe(),
            KeyCode::Char('m') => self.open_merge_prompt(),
            KeyCode::Char('R') => self.start_cache_rebuild(),
            KeyCode::Char('p') => {
                if self.current_tab() == Tab::Plugins {
                    self.open_plugin_prop_editor();
                } else if self.current_tab() == Tab::History {
                    self.open_prune_menu();
                } else {
                    self.set_status(
                        "Press 'p' in Plugins to edit settings, or in History to prune.",
                    );
                }
            }
            KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::CONTROL) => self.save(true),
            KeyCode::Char('S') => self.open_save_as_prompt(),
            KeyCode::Char('s') => self.save(false),
            KeyCode::Char('r') => {
                if self.dirty {
                    self.request_discard(DiscardTarget::Reload);
                } else {
                    self.reload();
                }
            }
            _ => {}
        }
        Ok(None)
    }

    fn update(&mut self, action: Action) -> color_eyre::Result<Option<Action>> {
        if action == Action::Quit && self.dirty {
            self.request_discard(DiscardTarget::Quit);
        }
        Ok(None)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) -> color_eyre::Result<()> {
        self.mouse_regions = MouseRegions::default();
        let theme = self.theme();
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Length(9),
                Constraint::Min(0),
                Constraint::Length(2),
            ])
            .split(area);

        self.draw_banner(frame, chunks[1], theme);

        let titles: Vec<Line> = Tab::ALL.iter().map(|t| Line::from(t.title())).collect();
        let dirty_mark = if self.dirty { " *" } else { "" };
        let tabs = Tabs::new(titles)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme.border))
                    .style(Style::default().fg(theme.text))
                    .title(format!(
                        " Grayjay Export · {} · {}{} ",
                        self.theme_name.label(),
                        self.path.display(),
                        dirty_mark
                    )),
            )
            .select(self.tab_index)
            .highlight_style(
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            );
        frame.render_widget(tabs, chunks[0]);

        if self.current_tab() == Tab::Overview {
            self.mouse_regions.overview = Some(chunks[2]);
            let p = Paragraph::new(self.overview_text())
                .block(Block::default().borders(Borders::ALL).title(" Overview "))
                .wrap(Wrap { trim: false })
                .scroll((self.detail_scroll, 0));
            frame.render_widget(p, chunks[2]);
        } else {
            let body = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
                .split(chunks[2]);
            self.mouse_regions.list = Some(body[0]);
            self.mouse_regions.detail = Some(body[1]);

            let items: Vec<ListItem> = match self.current_tab() {
                Tab::Settings => {
                    let map = self
                        .archive
                        .settings
                        .as_ref()
                        .map(|s| s.to_property_map())
                        .unwrap_or_default();
                    map.iter()
                        .map(|(k, v)| {
                            let preview = truncate(&format_setting_value(v), 28);
                            ListItem::new(format!("{k} = {preview}"))
                        })
                        .collect()
                }
                Tab::Subscriptions => self
                    .archive
                    .subscriptions
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let name = s.rsplit('/').next().unwrap_or(s.as_str());
                        ListItem::new(format!("{:>3}. {}", i + 1, name))
                    })
                    .collect(),
                Tab::Groups => self
                    .archive
                    .subscription_groups
                    .iter()
                    .map(|g| {
                        ListItem::new(format!("{} ({} URLs)", truncate(&g.name, 36), g.urls.len()))
                    })
                    .collect(),
                Tab::History => self
                    .archive
                    .history
                    .iter()
                    .map(|h| {
                        let t = if h.title.is_empty() { &h.url } else { &h.title };
                        ListItem::new(truncate(t, 50))
                    })
                    .collect(),
                Tab::Playlists => self
                    .archive
                    .playlists
                    .iter()
                    .map(|p| ListItem::new(truncate(p.lines().next().unwrap_or(""), 50)))
                    .collect(),
                Tab::Plugins => self
                    .plugin_keys()
                    .iter()
                    .map(|k| {
                        let url = self.archive.plugins.get(k).cloned().unwrap_or_default();
                        let sc = self
                            .archive
                            .plugin_settings
                            .get(k)
                            .map(|m| m.len())
                            .unwrap_or(0);
                        ListItem::new(truncate(&format!("{url}  [{sc} props]"), 50))
                    })
                    .collect(),
                Tab::Videos => self
                    .archive
                    .cache_videos
                    .iter()
                    .map(|v| {
                        let name = v.name.as_deref().unwrap_or("<unnamed>");
                        let author = v
                            .author
                            .as_ref()
                            .and_then(|a| a.name.as_deref())
                            .unwrap_or("");
                        if author.is_empty() {
                            ListItem::new(truncate(name, 50))
                        } else {
                            ListItem::new(truncate(&format!("{name} — {author}"), 50))
                        }
                    })
                    .collect(),
                Tab::Channels => self
                    .archive
                    .cache_channels
                    .iter()
                    .map(|c| {
                        let name = c.name.as_deref().unwrap_or("<unnamed>");
                        let subs = c.subscribers.map(|s| format!(" ({s})")).unwrap_or_default();
                        ListItem::new(format!("{}{}", truncate(name, 40), subs))
                    })
                    .collect(),
                Tab::Overview => vec![],
            };

            // Hide rows that do not match the incremental filter while keeping
            // the original row order and numbering.
            let visible = self.visible_indices();
            let items: Vec<ListItem> = if visible.len() == self.total_len() {
                items
            } else {
                let mut mask = vec![false; self.total_len()];
                for index in visible {
                    if let Some(slot) = mask.get_mut(index) {
                        *slot = true;
                    }
                }
                items
                    .into_iter()
                    .enumerate()
                    .filter_map(|(index, item)| {
                        mask.get(index).copied().unwrap_or(false).then_some(item)
                    })
                    .collect()
            };

            let mut title = if self.filter_is_active() {
                format!(
                    " {} ({}/{}) · /{}",
                    self.current_tab().title(),
                    self.list_len(),
                    self.total_len(),
                    truncate(self.filter(), 24)
                )
            } else {
                format!(" {} ({})", self.current_tab().title(), self.list_len())
            };
            let sort_marker = self.sort_modes[self.tab_index].marker();
            if !sort_marker.is_empty() {
                title.push_str(&format!(" · sort {sort_marker}"));
            }
            title.push(' ');

            let block = Block::default().borders(Borders::ALL).title(title);
            if let Some(empty) = self.empty_state_text() {
                let paragraph =
                    Paragraph::new(Span::styled(empty, Style::default().fg(theme.muted)))
                        .block(block)
                        .wrap(Wrap { trim: false });
                frame.render_widget(paragraph, body[0]);
            } else {
                let list = List::new(items)
                    .block(block)
                    .highlight_style(
                        Style::default()
                            .bg(theme.selected_bg)
                            .add_modifier(Modifier::BOLD),
                    )
                    .highlight_symbol("▶ ");
                frame.render_stateful_widget(list, body[0], &mut self.list_state);
            }

            let detail = Paragraph::new(self.detail_text())
                .block(Block::default().borders(Borders::ALL).title(" Detail "))
                .wrap(Wrap { trim: false })
                .scroll((self.detail_scroll, 0));
            frame.render_widget(detail, body[1]);
        }

        let help = self.footer_hints(chunks[3].width);
        let status_text = self.status.clone();
        let status_color = if status_text.contains("failed") || status_text.contains("rror") {
            theme.error
        } else if status_text.contains("Saved")
            || status_text.contains("added")
            || status_text.contains("updated")
            || status_text.contains("created")
            || status_text.contains("Theme:")
        {
            theme.success
        } else {
            theme.accent
        };
        let status = Paragraph::new(vec![
            Line::from(Span::styled(help, Style::default().fg(theme.muted))),
            Line::from(Span::styled(status_text, Style::default().fg(status_color))),
        ])
        .block(
            Block::default()
                .borders(Borders::TOP)
                .border_style(Style::default().fg(theme.border)),
        );
        frame.render_widget(status, chunks[3]);

        match self.mode {
            InputMode::Editing => self.draw_editor(frame, area),
            InputMode::ConfirmDelete => self.draw_confirm(frame, area),
            InputMode::ConfirmDiscard => self.draw_confirm_discard(frame, area),
            InputMode::ConfirmExternalChange => self.draw_confirm_external(frame, area),
            InputMode::PropertyList => self.draw_property_editor(frame, area),
            InputMode::GroupEditor => self.draw_group_editor(frame, area),
            InputMode::Filter => self.draw_filter(frame, area),
            InputMode::PruneMenu => self.draw_prune_menu(frame, area),
            InputMode::PruneInput => self.draw_prune_input(frame, area),
            InputMode::MergeInput => self.draw_merge_input(frame, area),
            InputMode::SaveAsInput => self.draw_save_as_input(frame, area),
            InputMode::Help => self.draw_help(frame, area),
            InputMode::ConfigMenu => self.draw_config_menu(frame, area),
            InputMode::CommandPalette => self.draw_palette(frame, area),
            InputMode::Normal => {}
        }

        Ok(())
    }
}
