use super::helpers::*;
use super::*;

impl Explorer {
    pub(super) fn start_add(&mut self) {
        match self.current_tab() {
            Tab::Overview => self.set_status("Overview is read-only."),
            Tab::Settings => {
                self.open_property_editor_at(PropTarget::GlobalSettings, 0);
                self.start_prop_add();
            }
            Tab::Subscriptions => self.begin_edit(EditState {
                kind: EditKind::Subscription,
                buffer: String::new(),
                is_new: true,
                temp: vec![],
                index: None,
                aux: None,
                prompt: "Add subscription URL (Enter save, Esc cancel):".into(),
            }),
            Tab::Playlists => self.begin_edit(EditState {
                kind: EditKind::Playlist,
                buffer: String::new(),
                is_new: true,
                temp: vec![],
                index: None,
                aux: None,
                prompt: "Add playlist entry (multiline, Ctrl+S save, Esc cancel):".into(),
            }),
            Tab::Groups => self.begin_edit(EditState {
                kind: EditKind::GroupName,
                buffer: String::new(),
                is_new: true,
                temp: vec![],
                index: None,
                aux: None,
                prompt: "New group - name (Enter create, Esc cancel):".into(),
            }),
            Tab::History => self.begin_edit(EditState {
                kind: EditKind::HistoryUrl,
                buffer: String::new(),
                is_new: true,
                temp: vec![],
                index: None,
                aux: None,
                prompt: "New history - URL (Enter next, Esc cancel):".into(),
            }),
            Tab::Plugins => self.begin_edit(EditState {
                kind: EditKind::PluginId,
                buffer: String::new(),
                is_new: true,
                temp: vec![],
                index: None,
                aux: None,
                prompt: "New plugin - ID/UUID (Enter next, Esc cancel):".into(),
            }),
            Tab::Videos => {
                let template = serde_json::json!({
                    "id": {"platform": "YouTube", "value": "", "pluginId": ""},
                    "name": "",
                    "thumbnails": {"sources": []},
                    "author": null,
                    "datetime": 0,
                    "url": ""
                });
                self.begin_edit(EditState {
                    kind: EditKind::VideoJson,
                    buffer: serde_json::to_string_pretty(&template).unwrap_or_default(),
                    is_new: true,
                    temp: vec![],
                    index: None,
                    aux: None,
                    prompt: "Add cached video as JSON (Ctrl+S save, Esc cancel):".into(),
                });
            }
            Tab::Channels => {
                let template = serde_json::json!({
                    "id": {"platform": "YouTube", "value": "", "pluginId": ""},
                    "name": "",
                    "url": "",
                    "links": {},
                    "urlAlternatives": []
                });
                self.begin_edit(EditState {
                    kind: EditKind::ChannelJson,
                    buffer: serde_json::to_string_pretty(&template).unwrap_or_default(),
                    is_new: true,
                    temp: vec![],
                    index: None,
                    aux: None,
                    prompt: "Add cached channel as JSON (Ctrl+S save, Esc cancel):".into(),
                });
            }
        }
    }

    pub(super) fn start_edit(&mut self) {
        let Some(i) = self.selected() else {
            self.set_status("Nothing selected.");
            return;
        };
        match self.current_tab() {
            Tab::Overview => self.set_status("Overview is read-only."),
            Tab::Settings => {
                let keys = self.settings_keys();
                if let Some(key) = keys.get(i).cloned() {
                    let selected = keys.iter().position(|k| k == &key).unwrap_or(0);
                    self.open_property_editor_at(PropTarget::GlobalSettings, selected);
                    self.start_prop_edit();
                }
            }
            Tab::Subscriptions => {
                if let Some(v) = self.archive.subscriptions.get(i).cloned() {
                    self.begin_edit(EditState {
                        kind: EditKind::Subscription,
                        buffer: v,
                        is_new: false,
                        temp: vec![],
                        index: Some(i),
                        aux: None,
                        prompt: "Edit subscription URL (Enter save, Esc cancel):".into(),
                    });
                }
            }
            Tab::Playlists => {
                if let Some(v) = self.archive.playlists.get(i).cloned() {
                    self.begin_edit(EditState {
                        kind: EditKind::Playlist,
                        buffer: v,
                        is_new: false,
                        temp: vec![],
                        index: Some(i),
                        aux: None,
                        prompt: "Edit playlist (multiline, Ctrl+S save, Esc cancel):".into(),
                    });
                }
            }
            Tab::Groups => {
                self.open_group_editor(i);
            }
            Tab::History => {
                if let Some(h) = self.archive.history.get(i).cloned() {
                    self.begin_edit(EditState {
                        kind: EditKind::HistoryUrl,
                        buffer: h.url,
                        is_new: false,
                        temp: vec![h.datetime.to_string(), h.position.to_string(), h.title],
                        index: Some(i),
                        aux: None,
                        prompt: "Edit history - URL (Enter next, Esc cancel):".into(),
                    });
                }
            }
            Tab::Plugins => {
                let keys = self.plugin_keys();
                if let Some(k) = keys.get(i).cloned() {
                    let url = self.archive.plugins.get(&k).cloned().unwrap_or_default();
                    self.begin_edit(EditState {
                        kind: EditKind::PluginUrl,
                        buffer: url,
                        is_new: false,
                        temp: vec![],
                        index: Some(i),
                        aux: Some(k),
                        prompt: "Edit plugin config URL (Enter save, Esc cancel):".into(),
                    });
                }
            }
            Tab::Videos => {
                if let Some(v) = self.archive.cache_videos.get(i) {
                    let buf = serde_json::to_string_pretty(v).unwrap_or_default();
                    self.begin_edit(EditState {
                        kind: EditKind::VideoJson,
                        buffer: buf,
                        is_new: false,
                        temp: vec![],
                        index: Some(i),
                        aux: None,
                        prompt: "Edit cached video JSON (Ctrl+S save, Esc cancel):".into(),
                    });
                }
            }
            Tab::Channels => {
                if let Some(c) = self.archive.cache_channels.get(i) {
                    let buf = serde_json::to_string_pretty(c).unwrap_or_default();
                    self.begin_edit(EditState {
                        kind: EditKind::ChannelJson,
                        buffer: buf,
                        is_new: false,
                        temp: vec![],
                        index: Some(i),
                        aux: None,
                        prompt: "Edit cached channel JSON (Ctrl+S save, Esc cancel):".into(),
                    });
                }
            }
        }
    }

    pub(super) fn start_delete(&mut self) {
        if self.current_tab() == Tab::Overview {
            self.set_status("Nothing to delete in Overview.");
            return;
        }
        let Some(i) = self.selected() else {
            self.set_status("Nothing selected.");
            return;
        };
        if self.current_tab() == Tab::Settings {
            self.open_property_editor_at(PropTarget::GlobalSettings, i);
            self.start_prop_delete();
            return;
        }
        self.pending_delete = Some(DeleteTarget::Item);
        self.set_mode(InputMode::ConfirmDelete);
        self.set_status("Delete selected item? (y/n)");
    }

    pub(super) fn apply_delete(&mut self) {
        let Some(i) = self.selected() else {
            self.set_mode(InputMode::Normal);
            self.pending_delete = None;
            return;
        };
        if self.current_tab() != Tab::Overview {
            self.push_undo();
        }
        match self.current_tab() {
            Tab::Overview => {}
            Tab::Settings => {
                let keys = self.settings_keys();
                if let Some(key) = keys.get(i)
                    && let Some(s) = self.archive.settings.as_mut()
                {
                    s.remove_property(key);
                }
            }
            Tab::Subscriptions => {
                if i < self.archive.subscriptions.len() {
                    self.archive.subscriptions.remove(i);
                }
            }
            Tab::Groups => {
                if i < self.archive.subscription_groups.len() {
                    self.archive.subscription_groups.remove(i);
                }
            }
            Tab::History => {
                if i < self.archive.history.len() {
                    self.archive.history.remove(i);
                }
            }
            Tab::Playlists => {
                if i < self.archive.playlists.len() {
                    self.archive.playlists.remove(i);
                }
            }
            Tab::Plugins => {
                let keys = self.plugin_keys();
                if let Some(k) = keys.get(i) {
                    self.archive.plugins.remove(k);
                    self.archive.plugin_settings.remove(k);
                }
            }
            Tab::Videos => {
                if i < self.archive.cache_videos.len() {
                    self.archive.cache_videos.remove(i);
                }
            }
            Tab::Channels => {
                if i < self.archive.cache_channels.len() {
                    self.archive.cache_channels.remove(i);
                }
            }
        }
        self.dirty = true;
        let total = self.total_len();
        if total == 0 {
            self.list_state.select(None);
            self.detail_scroll = 0;
        } else {
            self.select_real(i.min(total - 1));
        }
        self.set_mode(InputMode::Normal);
        self.pending_delete = None;
        self.set_status("Item deleted.");
    }

    // ---- Edit application ----

    pub(super) fn apply_edit(&mut self, mut edit: EditState) -> Result<String, String> {
        match edit.kind {
            EditKind::Subscription => {
                let v = edit.buffer.trim().to_string();
                if v.is_empty() {
                    return Err("Subscription URL cannot be empty".into());
                }
                if let Some(i) = edit.index {
                    self.archive.subscriptions[i] = v;
                    Ok("Subscription updated.".into())
                } else {
                    self.archive.subscriptions.push(v);
                    self.list_state
                        .select(Some(self.archive.subscriptions.len() - 1));
                    Ok("Subscription added.".into())
                }
            }
            EditKind::Playlist => {
                let v = edit.buffer;
                if v.trim().is_empty() {
                    return Err("Playlist entry cannot be empty".into());
                }
                if let Some(i) = edit.index {
                    self.archive.playlists[i] = v;
                    Ok("Playlist updated.".into())
                } else {
                    self.archive.playlists.push(v);
                    self.list_state
                        .select(Some(self.archive.playlists.len() - 1));
                    Ok("Playlist added.".into())
                }
            }
            EditKind::GroupName => {
                let name = edit.buffer.trim().to_string();
                if name.is_empty() {
                    return Err("Group name cannot be empty".into());
                }
                if let Some(i) = edit.index {
                    if let Some(g) = self.archive.subscription_groups.get_mut(i) {
                        g.name = name;
                        g.last_change = now_unix();
                    }
                    Ok("Group name updated.".into())
                } else {
                    let ts = now_unix();
                    let group = SubscriptionGroup {
                        id: new_group_id(),
                        name,
                        image: None,
                        urls: Vec::new(),
                        last_change: ts,
                        creation_time: ts,
                    };
                    self.archive.subscription_groups.push(group);
                    let idx = self.archive.subscription_groups.len() - 1;
                    self.select_real(idx);
                    // open editor so user can add URLs immediately
                    self.group_editor = Some(GroupEditorState {
                        group_index: idx,
                        selected: 0,
                        detail_scroll: 0,
                    });
                    Ok("Group created. Add URLs with 'a'.".into())
                }
            }
            EditKind::GroupUrl => {
                let url = edit.buffer.trim().to_string();
                if url.is_empty() {
                    return Err("URL cannot be empty".into());
                }
                let gi = edit
                    .index
                    .ok_or_else(|| "Group index missing".to_string())?;
                let g = self
                    .archive
                    .subscription_groups
                    .get_mut(gi)
                    .ok_or_else(|| "Group not found".to_string())?;
                if edit.is_new {
                    g.urls.push(url);
                    if let Some(ge) = &mut self.group_editor {
                        ge.selected = 4 + g.urls.len().saturating_sub(1);
                    }
                    g.last_change = now_unix();
                    Ok("URL added to group.".into())
                } else {
                    let url_idx: usize = edit
                        .aux
                        .as_deref()
                        .and_then(|s| s.parse().ok())
                        .ok_or_else(|| "URL index missing".to_string())?;
                    if url_idx >= g.urls.len() {
                        return Err("URL index out of range".into());
                    }
                    g.urls[url_idx] = url;
                    g.last_change = now_unix();
                    Ok("URL updated.".into())
                }
            }
            EditKind::HistoryUrl => {
                edit.temp.insert(0, edit.buffer.trim().to_string());
                let dt = edit.temp.get(1).cloned().unwrap_or_else(|| "0".into());
                self.begin_edit(EditState {
                    kind: EditKind::HistoryDatetime,
                    buffer: dt,
                    is_new: edit.is_new,
                    temp: edit.temp,
                    index: edit.index,
                    aux: None,
                    prompt: "History - datetime (unix seconds, Enter next):".into(),
                });
                Err("__TRANSITION__".into())
            }
            EditKind::HistoryDatetime => {
                edit.temp.insert(1, edit.buffer.trim().to_string());
                let pos = edit.temp.get(2).cloned().unwrap_or_else(|| "0".into());
                self.begin_edit(EditState {
                    kind: EditKind::HistoryPosition,
                    buffer: pos,
                    is_new: edit.is_new,
                    temp: edit.temp,
                    index: edit.index,
                    aux: None,
                    prompt: "History - position seconds (Enter next):".into(),
                });
                Err("__TRANSITION__".into())
            }
            EditKind::HistoryPosition => {
                edit.temp.insert(2, edit.buffer.trim().to_string());
                let title = edit.temp.get(3).cloned().unwrap_or_default();
                self.begin_edit(EditState {
                    kind: EditKind::HistoryTitle,
                    buffer: title,
                    is_new: edit.is_new,
                    temp: edit.temp,
                    index: edit.index,
                    aux: None,
                    prompt: "History - title (Enter save):".into(),
                });
                Err("__TRANSITION__".into())
            }
            EditKind::HistoryTitle => {
                let url = edit.temp.first().cloned().unwrap_or_default();
                let datetime: i64 = edit.temp.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                let position: i64 = edit.temp.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
                let title = edit.buffer;
                if url.trim().is_empty() {
                    return Err("History URL cannot be empty".into());
                }
                let entry = HistoryEntry {
                    url,
                    datetime,
                    position,
                    title,
                };
                if let Some(i) = edit.index {
                    self.archive.history[i] = entry;
                    Ok("History entry updated.".into())
                } else {
                    self.archive.history.push(entry);
                    let idx = self.archive.history.len() - 1;
                    self.select_real(idx);
                    Ok("History entry added.".into())
                }
            }
            EditKind::PluginId => {
                let id = edit.buffer.trim().to_string();
                if id.is_empty() {
                    return Err("Plugin ID cannot be empty".into());
                }
                edit.temp.push(id);
                self.begin_edit(EditState {
                    kind: EditKind::PluginUrl,
                    buffer: String::new(),
                    is_new: true,
                    temp: edit.temp,
                    index: None,
                    aux: None,
                    prompt: "Plugin - config URL (Enter save):".into(),
                });
                Err("__TRANSITION__".into())
            }
            EditKind::PluginUrl => {
                if edit.is_new {
                    let id = edit.temp.first().cloned().unwrap_or_default();
                    if id.is_empty() {
                        return Err("Plugin ID missing".into());
                    }
                    self.archive
                        .plugins
                        .insert(id.clone(), edit.buffer.trim().to_string());
                    self.archive.plugin_settings.entry(id.clone()).or_default();
                    let keys = self.plugin_keys();
                    if let Some(pos) = keys.iter().position(|k| k == &id) {
                        self.select_real(pos);
                    }
                    Ok("Plugin added.".into())
                } else if let Some(k) = edit.aux {
                    self.archive
                        .plugins
                        .insert(k, edit.buffer.trim().to_string());
                    Ok("Plugin URL updated.".into())
                } else {
                    Err("Plugin key missing".into())
                }
            }
            EditKind::VideoJson => {
                let v =
                    serde_json::from_str(&edit.buffer).map_err(|e| format!("Invalid JSON: {e}"))?;
                if let Some(i) = edit.index {
                    self.archive.cache_videos[i] = v;
                    Ok("Video updated.".into())
                } else {
                    self.archive.cache_videos.push(v);
                    let idx = self.archive.cache_videos.len() - 1;
                    self.select_real(idx);
                    Ok("Video added.".into())
                }
            }
            EditKind::ChannelJson => {
                let v =
                    serde_json::from_str(&edit.buffer).map_err(|e| format!("Invalid JSON: {e}"))?;
                if let Some(i) = edit.index {
                    self.archive.cache_channels[i] = v;
                    Ok("Channel updated.".into())
                } else {
                    self.archive.cache_channels.push(v);
                    let idx = self.archive.cache_channels.len() - 1;
                    self.select_real(idx);
                    Ok("Channel added.".into())
                }
            }
            EditKind::GlobalPropKey => {
                let key = edit.buffer.trim().to_string();
                if key.is_empty() {
                    return Err("Property name cannot be empty".into());
                }
                edit.temp = vec![key.clone()];
                self.begin_edit(EditState {
                    kind: EditKind::GlobalPropValue,
                    buffer: String::new(),
                    is_new: true,
                    temp: edit.temp,
                    index: None,
                    aux: Some("global".into()),
                    prompt: format!(
                        "Value for '{}' (JSON literal or plain text, Enter save):",
                        key
                    ),
                });
                Err("__TRANSITION__".into())
            }
            EditKind::GlobalPropValue => {
                let key = edit
                    .temp
                    .first()
                    .cloned()
                    .ok_or_else(|| "Property key missing".to_string())?;
                let value = parse_setting_value(&edit.buffer);
                let settings = self.archive.ensure_settings();
                settings.set_property(&key, value)?;
                if self.current_tab() == Tab::Settings {
                    let keys = self.settings_keys();
                    if let Some(pos) = keys.iter().position(|k| k == &key) {
                        self.select_real(pos);
                    }
                }
                if let Some(p) = &mut self.prop_editor
                    && let PropTarget::GlobalSettings = p.target
                {
                    let pkeys = p.keys(&self.archive);
                    if let Some(pos) = pkeys.iter().position(|k| k == &key) {
                        p.selected = pos;
                    }
                }
                if edit.is_new {
                    Ok(format!("Property '{}' added.", key))
                } else {
                    Ok(format!("Property '{}' updated.", key))
                }
            }
            EditKind::PluginPropKey => {
                let plugin_id = edit
                    .aux
                    .clone()
                    .ok_or_else(|| "Plugin id missing".to_string())?;
                let key = edit.buffer.trim().to_string();
                if key.is_empty() {
                    return Err("Property name cannot be empty".into());
                }
                edit.temp = vec![key.clone()];
                self.begin_edit(EditState {
                    kind: EditKind::PluginPropValue,
                    buffer: String::new(),
                    is_new: true,
                    temp: edit.temp,
                    index: None,
                    aux: Some(plugin_id),
                    prompt: format!(
                        "Value for '{}' (text, or 'null' for null, Enter save):",
                        key
                    ),
                });
                Err("__TRANSITION__".into())
            }
            EditKind::PluginPropValue => {
                let plugin_id = edit
                    .aux
                    .clone()
                    .ok_or_else(|| "Plugin id missing".to_string())?;
                let key = edit
                    .temp
                    .first()
                    .cloned()
                    .ok_or_else(|| "Property key missing".to_string())?;
                let value = parse_plugin_setting_value(&edit.buffer);
                let map = self
                    .archive
                    .plugin_settings
                    .entry(plugin_id.clone())
                    .or_default();
                map.insert(key.clone(), value);
                if let Some(p) = &mut self.prop_editor
                    && let PropTarget::PluginSettings(id) = &p.target
                    && id == &plugin_id
                {
                    let keys = p.keys(&self.archive);
                    if let Some(pos) = keys.iter().position(|k| k == &key) {
                        p.selected = pos;
                    }
                }
                if edit.is_new {
                    Ok(format!("Plugin setting '{}' added.", key))
                } else {
                    Ok(format!("Plugin setting '{}' updated.", key))
                }
            }
        }
    }

    pub(super) fn handle_edit_key(&mut self, key: KeyEvent) {
        let is_multiline = self
            .edit
            .as_ref()
            .map(|e| {
                matches!(
                    e.kind,
                    EditKind::Playlist | EditKind::VideoJson | EditKind::ChannelJson
                )
            })
            .unwrap_or(false);

        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('s') {
            self.try_commit();
            return;
        }
        match key.code {
            KeyCode::Esc => {
                self.end_edit();
                self.set_status("Edit cancelled.");
            }
            KeyCode::Enter if !is_multiline => {
                self.try_commit();
            }
            KeyCode::Enter if is_multiline => {
                if let Some(e) = &mut self.edit {
                    e.buffer.push('\n');
                }
            }
            KeyCode::Backspace => {
                if let Some(e) = &mut self.edit {
                    e.buffer.pop();
                }
            }
            KeyCode::Tab if is_multiline => {
                if let Some(e) = &mut self.edit {
                    e.buffer.push_str("  ");
                }
            }
            KeyCode::Char(c) => {
                if let Some(e) = &mut self.edit {
                    e.buffer.push(c);
                }
            }
            _ => {}
        }
    }

    pub(super) fn try_commit(&mut self) {
        let Some(edit) = self.edit.clone() else {
            return;
        };
        let step = UndoStep {
            archive: self.archive.clone(),
            dirty: self.dirty,
        };
        match self.apply_edit(edit) {
            Ok(msg) => {
                self.record_undo(step);
                self.dirty = true;
                self.edit = None;
                self.end_edit();
                self.set_status(msg);
            }
            Err(e) if e == "__TRANSITION__" => {
                // transitioned to next step; keep editing mode
            }
            Err(e) => {
                self.set_status(format!("Error: {e}"));
                // keep editor open for correction
            }
        }
    }
}
