use super::helpers::*;
use super::*;

impl Explorer {
    // ---- Group editor ----

    pub(super) fn open_group_editor(&mut self, group_index: usize) {
        if group_index >= self.archive.subscription_groups.len() {
            self.set_status("Invalid group selection.");
            return;
        }
        self.group_editor = Some(GroupEditorState {
            group_index,
            selected: 0,
            detail_scroll: 0,
        });
        self.set_mode(InputMode::GroupEditor);
        self.set_status("Group editor: a add URL, e edit, x delete, j/k scroll, Esc back, s save.");
    }

    pub(super) fn group_item_count(&self) -> usize {
        let Some(ge) = &self.group_editor else {
            return 0;
        };
        let Some(g) = self.archive.subscription_groups.get(ge.group_index) else {
            return 0;
        };
        // 0: name, 1: id (readonly), 2: image (readonly), 3: url count (readonly), 4+: urls
        4 + g.urls.len()
    }

    pub(super) fn group_move_down(&mut self) {
        let len = self.group_item_count();
        if len == 0 {
            return;
        }
        if let Some(ge) = &mut self.group_editor {
            ge.selected = (ge.selected + 1).min(len - 1);
            ge.detail_scroll = 0;
        }
    }

    pub(super) fn group_move_up(&mut self) {
        let len = self.group_item_count();
        if len == 0 {
            return;
        }
        if let Some(ge) = &mut self.group_editor {
            ge.selected = ge.selected.saturating_sub(1);
            ge.detail_scroll = 0;
        }
    }

    pub(super) fn start_group_add_url(&mut self) {
        let Some(ge) = &self.group_editor else {
            return;
        };
        self.begin_edit(EditState {
            kind: EditKind::GroupUrl,
            buffer: String::new(),
            is_new: true,
            temp: vec![],
            index: Some(ge.group_index),
            aux: None,
            prompt: "Add URL to group (Enter save, Esc cancel):".into(),
        });
    }

    pub(super) fn start_group_edit_selected(&mut self) {
        let Some(ge) = self.group_editor.clone() else {
            return;
        };
        let Some(g) = self
            .archive
            .subscription_groups
            .get(ge.group_index)
            .cloned()
        else {
            return;
        };
        match ge.selected {
            0 => self.begin_edit(EditState {
                kind: EditKind::GroupName,
                buffer: g.name,
                is_new: false,
                temp: vec![],
                index: Some(ge.group_index),
                aux: None,
                prompt: "Edit group name (Enter save, Esc cancel):".into(),
            }),
            1 => self.set_status("Group ID is read-only."),
            2 => self.set_status("Group image is read-only (preserved)."),
            3 => self.set_status("URLs count is read-only."),
            idx => {
                let url_idx = idx.saturating_sub(4);
                if let Some(url) = g.urls.get(url_idx).cloned() {
                    self.begin_edit(EditState {
                        kind: EditKind::GroupUrl,
                        buffer: url,
                        is_new: false,
                        temp: vec![],
                        index: Some(ge.group_index),
                        aux: Some(url_idx.to_string()),
                        prompt: "Edit group URL (Enter save, Esc cancel):".into(),
                    });
                } else {
                    self.set_status("No URL selected.");
                }
            }
        }
    }

    pub(super) fn start_group_delete_selected(&mut self) {
        let Some(ge) = &self.group_editor else {
            return;
        };
        if ge.selected >= 4 {
            let url_idx = ge.selected.saturating_sub(4);
            if let Some(g) = self.archive.subscription_groups.get(ge.group_index)
                && url_idx < g.urls.len()
            {
                self.pending_delete = Some(DeleteTarget::GroupUrl);
                self.set_mode(InputMode::ConfirmDelete);
                self.set_status("Remove selected URL from group? (y/n)");
                return;
            }
            self.set_status("No URL selected.");
        } else {
            self.set_status(
                "Only URLs can be removed here (use Groups tab to delete the whole group).",
            );
        }
    }

    pub(super) fn apply_delete_group_url(&mut self) {
        let target = self.group_editor.as_ref().and_then(|ge| {
            (ge.selected >= 4).then_some((ge.group_index, ge.selected.saturating_sub(4)))
        });
        if let Some((group_index, url_idx)) = target
            && self
                .archive
                .subscription_groups
                .get(group_index)
                .is_some_and(|g| url_idx < g.urls.len())
        {
            self.push_undo();
            if let Some(g) = self.archive.subscription_groups.get_mut(group_index) {
                g.urls.remove(url_idx);
                g.last_change = now_unix();
            }
            self.dirty = true;
            let len = self
                .archive
                .subscription_groups
                .get(group_index)
                .map(|g| 4 + g.urls.len())
                .unwrap_or(4);
            if let Some(ge) = &mut self.group_editor
                && ge.selected >= len
                && len > 0
            {
                ge.selected = len - 1;
            }
            self.set_status("URL removed from group.");
        }
        self.pending_delete = None;
        self.set_mode(InputMode::GroupEditor);
    }

    pub(super) fn handle_group_editor_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.group_editor = None;
                self.set_mode(InputMode::Normal);
                self.set_status("Closed group editor.");
            }
            KeyCode::Char('j') => self.group_move_down(),
            KeyCode::Char('k') => self.group_move_up(),
            KeyCode::Down => {
                if let Some(ge) = &mut self.group_editor {
                    ge.detail_scroll = ge.detail_scroll.saturating_add(1);
                }
            }
            KeyCode::Up => {
                if let Some(ge) = &mut self.group_editor {
                    ge.detail_scroll = ge.detail_scroll.saturating_sub(1);
                }
            }
            KeyCode::Char('a') => self.start_group_add_url(),
            KeyCode::Char('e') | KeyCode::Enter => self.start_group_edit_selected(),
            KeyCode::Char('x') | KeyCode::Delete => self.start_group_delete_selected(),
            KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::CONTROL) => self.save(true),
            KeyCode::Char('s') => self.save(false),
            KeyCode::Home => {
                if let Some(ge) = &mut self.group_editor {
                    ge.selected = 0;
                    ge.detail_scroll = 0;
                }
            }
            KeyCode::End => {
                let len = self.group_item_count();
                if let Some(ge) = &mut self.group_editor {
                    if len > 0 {
                        ge.selected = len - 1;
                    }
                    ge.detail_scroll = 0;
                }
            }
            _ => {}
        }
    }

    pub(super) fn draw_group_editor(&mut self, frame: &mut Frame, area: Rect) {
        let theme = self.theme();
        let Some(ge) = &self.group_editor else {
            return;
        };
        let Some(g) = self.archive.subscription_groups.get(ge.group_index) else {
            return;
        };
        let popup_area = centered_rect(80, 70, area);
        frame.render_widget(Clear, popup_area);

        let title = format!(" Group: {} ", truncate(&g.name, 50));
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
            .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
            .split(chunks[0]);
        self.mouse_regions.group_list = Some(body[0]);
        self.mouse_regions.group_detail = Some(body[1]);

        let mut items: Vec<ListItem> = vec![
            ListItem::new(format!("Name: {}", g.name)),
            ListItem::new(format!("ID: {} (read-only)", g.id)),
            ListItem::new(format!("Image: {} (read-only)", summarize_image(&g.image))),
            ListItem::new(format!("URLs ({})", g.urls.len())),
        ];
        for (idx, url) in g.urls.iter().enumerate() {
            items.push(ListItem::new(format!(
                "{:>3}. {}",
                idx + 1,
                truncate(url, 60)
            )));
        }

        let mut lstate = ListState::default();
        let len = items.len();
        if len > 0 {
            lstate.select(Some(ge.selected.min(len - 1)));
        }
        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Group fields & URLs "),
            )
            .highlight_style(
                Style::default()
                    .bg(theme.selected_bg)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▶ ");
        frame.render_stateful_widget(list, body[0], &mut lstate);

        let detail = Paragraph::new(group_editor_detail_text(g, ge.selected, theme))
            .block(Block::default().borders(Borders::ALL).title(" Details "))
            .wrap(Wrap { trim: false })
            .scroll((ge.detail_scroll, 0));
        frame.render_widget(detail, body[1]);

        let help =
            " ↑/↓ select  a add URL  e edit name/URL  x remove URL  j/k scroll  s save  Esc back ";
        let help_p = Paragraph::new(Line::from(Span::styled(
            help,
            Style::default().fg(theme.muted),
        )));
        frame.render_widget(help_p, chunks[1]);
    }
}

pub(super) fn group_detail_text(g: &SubscriptionGroup, theme: Theme) -> Text<'static> {
    let mut lines = vec![
        Line::from(vec![
            Span::styled("Name: ", Style::default().fg(theme.title)),
            Span::raw(g.name.clone()),
        ]),
        Line::from(vec![
            Span::styled("ID: ", Style::default().fg(theme.title)),
            Span::raw(g.id.clone()),
        ]),
        Line::from(vec![
            Span::styled("Image: ", Style::default().fg(theme.title)),
            Span::raw(summarize_image(&g.image)),
        ]),
        Line::from(vec![
            Span::styled("URLs: ", Style::default().fg(theme.title)),
            Span::raw(g.urls.len().to_string()),
        ]),
        Line::from(vec![
            Span::styled("Last change: ", Style::default().fg(theme.title)),
            Span::raw(g.last_change.to_string()),
        ]),
        Line::from(vec![
            Span::styled("Created: ", Style::default().fg(theme.title)),
            Span::raw(g.creation_time.to_string()),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Press 'e'/Enter to open group editor (add/edit/remove URLs, rename).",
            Style::default().fg(theme.accent),
        )),
    ];
    if let Some(img) = &g.image {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Image details:",
            Style::default().fg(theme.title),
        )));
        let body = serde_json::to_string_pretty(img).unwrap_or_else(|_| img.to_string());
        for l in body.lines() {
            lines.push(Line::from(l.to_string()));
        }
    }
    if !g.urls.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "URLs:",
            Style::default().fg(theme.title),
        )));
        for (i, url) in g.urls.iter().enumerate() {
            lines.push(Line::from(format!("{:>3}. {}", i + 1, url)));
        }
    }
    Text::from(lines)
}

pub(super) fn group_editor_detail_text(
    g: &SubscriptionGroup,
    selected: usize,
    theme: Theme,
) -> Text<'static> {
    match selected {
        0 => {
            let mut lines = vec![
                Line::from(Span::styled(
                    "Group name",
                    Style::default()
                        .fg(theme.title)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(g.name.clone()),
                Line::from(""),
                Line::from(Span::styled(
                    "Press 'e' or Enter to rename this group.",
                    Style::default().fg(theme.accent),
                )),
            ];
            lines.push(Line::from(""));
            lines.push(Line::from(format!("ID: {}", g.id)));
            lines.push(Line::from(format!("URLs: {}", g.urls.len())));
            Text::from(lines)
        }
        1 => Text::from(vec![
            Line::from(Span::styled(
                "Group ID (read-only)",
                Style::default()
                    .fg(theme.title)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(g.id.clone()),
            Line::from(""),
            Line::from("The group ID is preserved as-is."),
        ]),
        2 => {
            let mut lines = vec![
                Line::from(Span::styled(
                    "Group image (read-only)",
                    Style::default()
                        .fg(theme.title)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(format!("Summary: {}", summarize_image(&g.image))),
            ];
            if let Some(img) = &g.image {
                lines.push(Line::from(""));
                let body = serde_json::to_string_pretty(img).unwrap_or_else(|_| img.to_string());
                for l in body.lines() {
                    lines.push(Line::from(l.to_string()));
                }
            } else {
                lines.push(Line::from(""));
                lines.push(Line::from(
                    "No image set. Existing image shapes are preserved.",
                ));
            }
            Text::from(lines)
        }
        3 => Text::from(vec![
            Line::from(Span::styled(
                "URLs",
                Style::default()
                    .fg(theme.title)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(format!("This group has {} URLs.", g.urls.len())),
            Line::from(""),
            Line::from(Span::styled(
                "Press 'a' to add a URL.",
                Style::default().fg(theme.accent),
            )),
        ]),
        idx => {
            let url_idx = idx.saturating_sub(4);
            if let Some(url) = g.urls.get(url_idx) {
                Text::from(vec![
                    Line::from(Span::styled(
                        format!("URL #{}", url_idx + 1),
                        Style::default()
                            .fg(theme.title)
                            .add_modifier(Modifier::BOLD),
                    )),
                    Line::from(""),
                    Line::from(url.clone()),
                    Line::from(""),
                    Line::from(Span::styled(
                        "Press 'e'/Enter to edit, 'x' to remove, 'a' to add another URL.",
                        Style::default().fg(theme.accent),
                    )),
                ])
            } else {
                Text::from(vec![
                    Line::from(Span::styled(
                        "URLs",
                        Style::default()
                            .fg(theme.title)
                            .add_modifier(Modifier::BOLD),
                    )),
                    Line::from(""),
                    Line::from(format!("This group has {} URLs.", g.urls.len())),
                    Line::from(""),
                    Line::from(Span::styled(
                        "Press 'a' to add a URL.",
                        Style::default().fg(theme.accent),
                    )),
                ])
            }
        }
    }
}
