use super::helpers::*;
use super::*;

impl Explorer {
    // ---- Plugin settings property editor (modal) ----

    pub(super) fn open_plugin_prop_editor(&mut self) {
        let Some(i) = self.selected() else {
            self.set_status("No plugin selected.");
            return;
        };
        let keys = self.plugin_keys();
        let Some(plugin_id) = keys.get(i).cloned() else {
            self.set_status("No plugin selected.");
            return;
        };
        self.archive
            .plugin_settings
            .entry(plugin_id.clone())
            .or_default();
        self.prop_editor = Some(PropEditorState {
            target: PropTarget::PluginSettings(plugin_id),
            selected: 0,
            detail_scroll: 0,
        });
        self.set_mode(InputMode::PropertyList);
        self.set_status("Plugin settings: a add, e edit, x delete, j/k scroll, Esc back, s save.");
    }

    pub(super) fn prop_list_len(&self) -> usize {
        self.prop_editor
            .as_ref()
            .map(|p| p.keys(&self.archive).len())
            .unwrap_or(0)
    }

    pub(super) fn prop_move_down(&mut self) {
        let len = self.prop_list_len();
        if len == 0 {
            return;
        }
        if let Some(p) = &mut self.prop_editor {
            p.selected = (p.selected + 1).min(len - 1);
            p.detail_scroll = 0;
        }
    }

    pub(super) fn prop_move_up(&mut self) {
        let len = self.prop_list_len();
        if len == 0 {
            return;
        }
        if let Some(p) = &mut self.prop_editor {
            p.selected = p.selected.saturating_sub(1);
            p.detail_scroll = 0;
        }
    }

    pub(super) fn start_prop_add(&mut self) {
        let Some(p) = &self.prop_editor else {
            return;
        };
        match &p.target {
            PropTarget::PluginSettings(plugin_id) => self.begin_edit(EditState {
                kind: EditKind::PluginPropKey,
                buffer: String::new(),
                is_new: true,
                temp: vec![],
                index: None,
                aux: Some(plugin_id.clone()),
                prompt: "Add plugin setting - key name (Enter next, Esc cancel):".into(),
            }),
            PropTarget::GlobalSettings => self.begin_edit(EditState {
                kind: EditKind::GlobalPropKey,
                buffer: String::new(),
                is_new: true,
                temp: vec![],
                index: None,
                aux: Some("global".into()),
                prompt: "Add setting - key name (Enter next, Esc cancel):".into(),
            }),
        }
    }

    pub(super) fn start_prop_edit(&mut self) {
        let Some(pstate) = self.prop_editor.clone() else {
            return;
        };
        let keys = pstate.keys(&self.archive);
        let Some(key) = keys.get(pstate.selected).cloned() else {
            self.set_status("No property selected.");
            return;
        };
        match pstate.target {
            PropTarget::PluginSettings(plugin_id) => {
                let val = self
                    .archive
                    .plugin_settings
                    .get(&plugin_id)
                    .and_then(|m| m.get(&key))
                    .cloned()
                    .unwrap_or(None);
                self.begin_edit(EditState {
                    kind: EditKind::PluginPropValue,
                    buffer: format_plugin_setting_value(&val),
                    is_new: false,
                    temp: vec![key.clone()],
                    index: None,
                    aux: Some(plugin_id),
                    prompt: format!(
                        "Edit plugin setting '{}' (value, or 'null' to clear, Enter save):",
                        key
                    ),
                });
            }
            PropTarget::GlobalSettings => {
                let val = self
                    .archive
                    .settings
                    .as_ref()
                    .and_then(|s| s.to_property_map().get(&key).cloned());
                self.begin_edit(EditState {
                    kind: EditKind::GlobalPropValue,
                    buffer: val.map(|v| format_setting_value(&v)).unwrap_or_default(),
                    is_new: false,
                    temp: vec![key.clone()],
                    index: None,
                    aux: Some("global".into()),
                    prompt: format!(
                        "Edit setting '{}' (JSON literal or plain text, Enter save):",
                        key
                    ),
                });
            }
        }
    }

    pub(super) fn start_prop_delete(&mut self) {
        if self.prop_list_len() == 0 {
            self.set_status("No property selected.");
            return;
        }
        self.pending_delete = Some(DeleteTarget::Property);
        self.set_mode(InputMode::ConfirmDelete);
        self.set_status("Delete selected property? (y/n)");
    }

    pub(super) fn apply_delete_prop(&mut self) {
        let Some((target, selected)) = self
            .prop_editor
            .as_ref()
            .map(|p| (p.target.clone(), p.selected))
        else {
            self.pending_delete = None;
            self.set_mode(InputMode::PropertyList);
            return;
        };
        let keys = match &target {
            PropTarget::GlobalSettings => self
                .archive
                .settings
                .as_ref()
                .map(|s| s.to_property_map().keys().cloned().collect::<Vec<_>>())
                .unwrap_or_default(),
            PropTarget::PluginSettings(id) => self
                .archive
                .plugin_settings
                .get(id)
                .map(|m| m.keys().cloned().collect::<Vec<_>>())
                .unwrap_or_default(),
        };
        if let Some(key) = keys.get(selected).cloned() {
            self.push_undo();
            match &target {
                PropTarget::GlobalSettings => {
                    if let Some(s) = self.archive.settings.as_mut() {
                        s.remove_property(&key);
                    }
                }
                PropTarget::PluginSettings(id) => {
                    if let Some(m) = self.archive.plugin_settings.get_mut(id) {
                        m.remove(&key);
                    }
                }
            }
            self.dirty = true;
            let len = keys.len().saturating_sub(1);
            if let Some(p) = &mut self.prop_editor {
                if len == 0 {
                    p.selected = 0;
                } else if p.selected >= len {
                    p.selected = len - 1;
                }
            }
            self.set_status(format!("Property '{}' deleted.", key));
        }
        self.pending_delete = None;
        self.set_mode(InputMode::PropertyList);
    }

    pub(super) fn handle_property_list_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.prop_editor = None;
                self.set_mode(InputMode::Normal);
                self.set_status("Closed property editor.");
            }
            KeyCode::Down => self.prop_move_down(),
            KeyCode::Up => self.prop_move_up(),
            KeyCode::Char('j') => {
                if let Some(p) = &mut self.prop_editor {
                    p.detail_scroll = p.detail_scroll.saturating_add(1);
                }
            }
            KeyCode::Char('k') => {
                if let Some(p) = &mut self.prop_editor {
                    p.detail_scroll = p.detail_scroll.saturating_sub(1);
                }
            }
            KeyCode::Char('a') => self.start_prop_add(),
            KeyCode::Char('e') | KeyCode::Enter => self.start_prop_edit(),
            KeyCode::Char('x') | KeyCode::Delete => self.start_prop_delete(),
            KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::CONTROL) => self.save(true),
            KeyCode::Char('s') => self.save(false),
            KeyCode::Home => {
                if let Some(p) = &mut self.prop_editor {
                    p.selected = 0;
                    p.detail_scroll = 0;
                }
            }
            KeyCode::End => {
                let len = self.prop_list_len();
                if let Some(p) = &mut self.prop_editor {
                    if len > 0 {
                        p.selected = len - 1;
                    }
                    p.detail_scroll = 0;
                }
            }
            _ => {}
        }
    }

    pub(super) fn draw_property_editor(&mut self, frame: &mut Frame, area: Rect) {
        let theme = self.theme();
        let Some(pstate) = &self.prop_editor else {
            return;
        };
        let popup_area = centered_rect(80, 70, area);
        frame.render_widget(Clear, popup_area);

        let title = match &pstate.target {
            PropTarget::GlobalSettings => " Settings properties ".to_string(),
            PropTarget::PluginSettings(id) => format!(" Plugin settings: {} ", truncate(id, 40)),
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .style(Style::default().bg(theme.popup_bg).fg(theme.text))
            .border_style(Style::default().fg(theme.accent));
        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(0), Constraint::Length(1)])
            .split(inner);
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
            .split(chunks[0]);
        self.mouse_regions.property_list = Some(body[0]);
        self.mouse_regions.property_detail = Some(body[1]);

        let keys = pstate.keys(&self.archive);
        let items: Vec<ListItem> = keys
            .iter()
            .map(|k| {
                let preview = match &pstate.target {
                    PropTarget::GlobalSettings => self
                        .archive
                        .settings
                        .as_ref()
                        .and_then(|s| s.to_property_map().get(k).cloned())
                        .map(|v| truncate(&format_setting_value(&v), 24))
                        .unwrap_or_default(),
                    PropTarget::PluginSettings(id) => self
                        .archive
                        .plugin_settings
                        .get(id)
                        .and_then(|m| m.get(k).cloned())
                        .map(|v| truncate(&format_plugin_setting_value(&v), 24))
                        .unwrap_or_default(),
                };
                if preview.is_empty() {
                    ListItem::new(k.clone())
                } else {
                    ListItem::new(format!("{k} = {preview}"))
                }
            })
            .collect();

        let mut lstate = ListState::default();
        if !keys.is_empty() {
            lstate.select(Some(pstate.selected.min(keys.len() - 1)));
        }
        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title(" Properties "))
            .highlight_style(
                Style::default()
                    .bg(theme.selected_bg)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▶ ");
        frame.render_stateful_widget(list, body[0], &mut lstate);

        let detail_text =
            if let Some(key) = keys.get(pstate.selected.min(keys.len().saturating_sub(1))) {
                let mut lines = vec![
                    Line::from(vec![
                        Span::styled("Key: ", Style::default().fg(theme.title)),
                        Span::raw(key.clone()),
                    ]),
                    Line::from(""),
                    Line::from(Span::styled("Value:", Style::default().fg(theme.title))),
                ];
                let body_str = match &pstate.target {
                    PropTarget::GlobalSettings => self
                        .archive
                        .settings
                        .as_ref()
                        .and_then(|s| s.to_property_map().get(key).cloned())
                        .map(|v| {
                            serde_json::to_string_pretty(&v)
                                .unwrap_or_else(|_| format_setting_value(&v))
                        })
                        .unwrap_or_else(|| "(not set)".into()),
                    PropTarget::PluginSettings(id) => self
                        .archive
                        .plugin_settings
                        .get(id)
                        .and_then(|m| m.get(key).cloned())
                        .map(|v| format_plugin_setting_value(&v))
                        .unwrap_or_else(|| "(not set)".into()),
                };
                for l in body_str.lines() {
                    lines.push(Line::from(l.to_string()));
                }
                Text::from(lines)
            } else {
                Text::from("No properties. Press 'a' to add one.")
            };
        let detail = Paragraph::new(detail_text)
            .block(Block::default().borders(Borders::ALL).title(" Value "))
            .wrap(Wrap { trim: false })
            .scroll((pstate.detail_scroll, 0));
        frame.render_widget(detail, body[1]);

        let help = " ↑/↓ select  a add property  e edit value  x delete property  j/k scroll  s save  Esc back ";
        let help_p = Paragraph::new(Line::from(Span::styled(
            help,
            Style::default().fg(theme.muted),
        )));
        frame.render_widget(help_p, chunks[1]);
    }
}
