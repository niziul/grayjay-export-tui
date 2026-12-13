use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    prelude::*,
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Tabs, Wrap},
};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use super::Component;
use crate::{
    action::Action,
    config::Config,
    model::{
        CachedChannel, CachedVideo, DiskState, ExportArchive, HistoryEntry, SaveOutcome,
        SubscriptionGroup, format_plugin_setting_value, format_setting_value,
        parse_plugin_setting_value, parse_setting_value,
    },
    theme::{Theme, ThemeName},
    tui::Event,
};
mod component;
mod palette;
mod view;

mod editor;
mod groups;
mod properties;

mod helpers;
mod hints;
mod input;
mod save;
mod tools;

const BANNER: [&str; 9] = [
    "   ▄██████▄     ▄████████    ▄████████ ▄██   ▄        ▄█    ▄████████ ▄██   ▄  ",
    "  ███    ███   ███    ███   ███    ███ ███   ██▄     ███   ███    ███ ███   ██▄",
    "  ███    █▀    ███    ███   ███    ███ ███▄▄▄███     ███   ███    ███ ███▄▄▄███",
    " ▄███         ▄███▄▄▄▄██▀   ███    ███ ▀▀▀▀▀▀███     ███   ███    ███ ▀▀▀▀▀▀███",
    "▀▀███ ████▄  ▀▀███▀▀▀▀▀   ▀███████████ ▄██   ███     ███ ▀███████████ ▄██   ███",
    "  ███    ███ ▀███████████   ███    ███ ███   ███     ███   ███    ███ ███   ███",
    "  ███    ███   ███    ███   ███    ███ ███   ███     ███   ███    ███ ███   ███",
    "  ████████▀    ███    ███   ███    █▀   ▀█████▀  █▄ ▄███   ███    █▀   ▀█████▀ ",
    "               ███    ███                        ▀▀▀▀▀▀                        ",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    Settings,
    Subscriptions,
    Groups,
    History,
    Playlists,
    Plugins,
    Videos,
    Channels,
}

impl Tab {
    const ALL: [Tab; 9] = [
        Tab::Overview,
        Tab::Settings,
        Tab::Subscriptions,
        Tab::Groups,
        Tab::History,
        Tab::Playlists,
        Tab::Plugins,
        Tab::Videos,
        Tab::Channels,
    ];

    fn title(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Settings => "Settings",
            Tab::Subscriptions => "Subscriptions",
            Tab::Groups => "Groups",
            Tab::History => "History",
            Tab::Playlists => "Playlists",
            Tab::Plugins => "Plugins",
            Tab::Videos => "Videos",
            Tab::Channels => "Channels",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum InputMode {
    #[default]
    Normal,
    Editing,
    ConfirmDelete,
    PropertyList,
    GroupEditor,
    ConfirmDiscard,
    ConfirmExternalChange,
    Filter,
    PruneMenu,
    PruneInput,
    MergeInput,
    SaveAsInput,
    Help,
    ConfigMenu,
    CommandPalette,
}

#[derive(Default, Clone, Copy)]
struct MouseRegions {
    overview: Option<Rect>,
    list: Option<Rect>,
    detail: Option<Rect>,
    help: Option<Rect>,
    property_list: Option<Rect>,
    property_detail: Option<Rect>,
    group_list: Option<Rect>,
    group_detail: Option<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Subscription,
    Playlist,
    GroupName,
    GroupUrl,
    HistoryUrl,
    HistoryDatetime,
    HistoryPosition,
    HistoryTitle,
    PluginId,
    PluginUrl,
    VideoJson,
    ChannelJson,
    GlobalPropKey,
    GlobalPropValue,
    PluginPropKey,
    PluginPropValue,
}

#[derive(Debug, Clone)]
struct EditState {
    kind: EditKind,
    buffer: String,
    is_new: bool,
    /// For multi-step flows and carrying context (e.g. property key, plugin id).
    temp: Vec<String>,
    /// Main-list index for replace operations.
    index: Option<usize>,
    /// Auxiliary context (e.g. plugin key for URL edit, "global", plugin id, or group url index).
    aux: Option<String>,
    prompt: String,
}

#[derive(Debug, Clone)]
enum PropTarget {
    GlobalSettings,
    PluginSettings(String),
}

impl PropTarget {
    fn label(&self) -> String {
        match self {
            Self::GlobalSettings => "archive settings".to_string(),
            Self::PluginSettings(id) => {
                format!("plugin settings for {}", helpers::truncate(id, 24))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigMenuItem {
    Theme,
    ArchiveSettings,
    PluginSettings,
    Paths,
}

impl ConfigMenuItem {
    const ALL: [Self; 4] = [
        Self::Theme,
        Self::ArchiveSettings,
        Self::PluginSettings,
        Self::Paths,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Theme => "Color theme",
            Self::ArchiveSettings => "Archive settings",
            Self::PluginSettings => "Plugin settings",
            Self::Paths => "Config & data paths",
        }
    }
}

#[derive(Debug, Clone)]
struct PropEditorState {
    target: PropTarget,
    selected: usize,
    detail_scroll: u16,
}

impl PropEditorState {
    fn keys(&self, archive: &ExportArchive) -> Vec<String> {
        match &self.target {
            PropTarget::GlobalSettings => archive
                .settings
                .as_ref()
                .map(|s| s.to_property_map().keys().cloned().collect())
                .unwrap_or_default(),
            PropTarget::PluginSettings(id) => archive
                .plugin_settings
                .get(id)
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone)]
struct GroupEditorState {
    group_index: usize,
    selected: usize,
    detail_scroll: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeleteTarget {
    Item,
    Property,
    GroupUrl,
    Duplicates,
    HistoryPrune { mode: PruneMode, value: usize },
    CacheOrphans { videos: usize, channels: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PruneMode {
    OlderThanDays,
    KeepLast,
}

impl PruneMode {
    const ALL: [Self; 2] = [Self::OlderThanDays, Self::KeepLast];

    fn label(self) -> &'static str {
        match self {
            Self::OlderThanDays => "Delete entries older than N days",
            Self::KeepLast => "Keep only the newest N entries",
        }
    }
}

#[derive(Debug, Clone)]
struct PruneState {
    mode: PruneMode,
    buffer: String,
}

/// What a merge changed, for the status line.
#[derive(Debug, Default, PartialEq, Eq)]
struct MergeReport {
    subscriptions: usize,
    playlists: usize,
    new_groups: usize,
    updated_groups: usize,
    group_urls: usize,
}

impl MergeReport {
    fn total(&self) -> usize {
        self.subscriptions + self.playlists + self.new_groups + self.group_urls
    }

    fn summary(&self, source: &std::path::Path) -> String {
        if self.total() == 0 {
            return format!("Nothing new to merge from {}.", source.display());
        }
        let mut parts = Vec::new();
        if self.subscriptions > 0 {
            parts.push(format!("{} subscriptions", self.subscriptions));
        }
        if self.playlists > 0 {
            parts.push(format!("{} playlists", self.playlists));
        }
        if self.new_groups > 0 {
            parts.push(format!("{} new groups", self.new_groups));
        }
        if self.updated_groups > 0 {
            parts.push(format!("{} updated groups", self.updated_groups));
        }
        if self.group_urls > 0 {
            parts.push(format!("{} group URLs", self.group_urls));
        }
        format!("Merged {} from {}.", parts.join(", "), source.display())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SortMode {
    #[default]
    Archive,
    Ascending,
    Descending,
}

impl SortMode {
    fn next(self) -> Self {
        match self {
            Self::Archive => Self::Ascending,
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Archive,
        }
    }

    fn marker(self) -> &'static str {
        match self {
            Self::Archive => "",
            Self::Ascending => "↑",
            Self::Descending => "↓",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiscardTarget {
    Quit,
    Reload,
}

/// Save that was interrupted because the file changed on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingExternal {
    path: PathBuf,
    save_as: bool,
}

/// One reversible step: the archive and dirty flag before a change.
#[derive(Debug)]
struct UndoStep {
    archive: ExportArchive,
    dirty: bool,
}

/// At most this many edits can be undone.
const UNDO_LIMIT: usize = 20;

#[derive(Default)]
pub struct Explorer {
    command_tx: Option<UnboundedSender<Action>>,
    config: Config,
    archive: ExportArchive,
    path: PathBuf,
    /// Identity of the file when it was loaded or last saved.
    disk_state: DiskState,
    tab_index: usize,
    list_state: ListState,
    detail_scroll: u16,
    mouse_regions: MouseRegions,
    mode: InputMode,
    edit: Option<EditState>,
    status: String,
    dirty: bool,
    prop_editor: Option<PropEditorState>,
    group_editor: Option<GroupEditorState>,
    pending_delete: Option<DeleteTarget>,
    pending_discard: Option<DiscardTarget>,
    pending_external: Option<PendingExternal>,
    /// Incremental filter query per tab; empty means everything is shown.
    filters: [String; Tab::ALL.len()],
    /// Display order per tab; archive order by default.
    sort_modes: [SortMode; Tab::ALL.len()],
    prune: Option<PruneState>,
    prune_selected: usize,
    merge_buffer: String,
    save_as_buffer: String,
    /// Recent pre-change snapshots, oldest first.
    undo: VecDeque<UndoStep>,
    theme_name: ThemeName,
    help_scroll: u16,
    config_menu_selected: usize,
    palette_query: String,
    palette_selected: usize,
    palette_prior_mode: Option<InputMode>,
}

impl Explorer {
    pub fn new(archive: ExportArchive, path: PathBuf) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        let unparsed = archive.unparsed_count();
        let disk_state = DiskState::capture(&path).unwrap_or_default();
        let mut explorer = Self {
            command_tx: None,
            config: Config::default(),
            archive,
            path,
            disk_state,
            tab_index: 0,
            list_state,
            detail_scroll: 0,
            mouse_regions: MouseRegions::default(),
            mode: InputMode::Normal,
            edit: None,
            status: "Loaded. ←/→ tabs, ↑/↓ select, a add, e edit, x delete, s save, q quit".into(),
            dirty: false,
            prop_editor: None,
            group_editor: None,
            pending_delete: None,
            pending_discard: None,
            pending_external: None,
            filters: Default::default(),
            sort_modes: Default::default(),
            prune: None,
            prune_selected: 0,
            merge_buffer: String::new(),
            save_as_buffer: String::new(),
            undo: VecDeque::new(),
            theme_name: ThemeName::default(),
            help_scroll: 0,
            config_menu_selected: 0,
            palette_query: String::new(),
            palette_selected: 0,
            palette_prior_mode: None,
        };
        if unparsed > 0 {
            explorer.set_status(format!(
                "Loaded with {unparsed} unparsed item(s) kept as-is; s is blocked, Ctrl-S saves anyway."
            ));
        }
        explorer
    }

    fn theme(&self) -> Theme {
        Theme::new(self.theme_name)
    }

    fn set_theme(&mut self, name: ThemeName) {
        if self.theme_name != name {
            self.theme_name = name;
            self.set_status(format!("Theme: {}.", name.label()));
        }
    }

    fn cycle_theme(&mut self) {
        let next = self.theme_name.next();
        self.set_theme(next);
    }

    fn config_menu_item(&self) -> ConfigMenuItem {
        ConfigMenuItem::ALL[self.config_menu_selected.min(ConfigMenuItem::ALL.len() - 1)]
    }

    fn open_property_editor_at(&mut self, target: PropTarget, selected: usize) {
        if matches!(target, PropTarget::GlobalSettings) {
            self.archive.ensure_settings();
        }
        let label = target.label();
        self.prop_editor = Some(PropEditorState {
            target,
            selected,
            detail_scroll: 0,
        });
        self.set_mode(InputMode::PropertyList);
        self.set_status(format!(
            "Editing {label}. a add, e edit, x delete, Esc back."
        ));
    }

    fn activate_config_item(&mut self) {
        match self.config_menu_item() {
            ConfigMenuItem::Theme => self.cycle_theme(),
            ConfigMenuItem::ArchiveSettings => {
                self.open_property_editor_at(PropTarget::GlobalSettings, 0);
            }
            ConfigMenuItem::PluginSettings => {
                let Some(id) = self
                    .plugin_keys()
                    .get(self.selected().unwrap_or(0))
                    .cloned()
                else {
                    self.set_status("No plugin available to configure.");
                    return;
                };
                self.open_property_editor_at(PropTarget::PluginSettings(id), 0);
            }
            ConfigMenuItem::Paths => {
                self.set_status(format!(
                    "Config: {} · Data: {}",
                    crate::config::get_config_dir().display(),
                    crate::config::get_data_dir().display()
                ));
            }
        }
    }

    fn handle_config_menu_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.set_mode(InputMode::Normal);
                self.set_status("Closed config menu.");
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.config_menu_selected = self.config_menu_selected.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.config_menu_selected =
                    (self.config_menu_selected + 1).min(ConfigMenuItem::ALL.len() - 1);
            }
            KeyCode::Left | KeyCode::Char('h')
                if self.config_menu_item() == ConfigMenuItem::Theme =>
            {
                self.set_theme(self.theme_name.previous());
            }
            KeyCode::Right | KeyCode::Char('l')
                if self.config_menu_item() == ConfigMenuItem::Theme =>
            {
                self.cycle_theme();
            }
            KeyCode::Char(c @ ('1'..='9')) if self.config_menu_item() == ConfigMenuItem::Theme => {
                if let Some(index) = c.to_digit(10) {
                    self.set_theme(ThemeName::at((index as usize).saturating_sub(1)));
                }
            }
            KeyCode::Char('t') => self.cycle_theme(),
            KeyCode::Enter => self.activate_config_item(),
            _ => {}
        }
    }

    fn handle_help_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::Char('?') => {
                self.set_mode(InputMode::Normal);
                self.set_status("Closed help.");
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.help_scroll = self.help_scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.help_scroll = self.help_scroll.saturating_add(1);
            }
            _ => {}
        }
    }

    fn send(&self, action: Action) {
        if let Some(tx) = &self.command_tx {
            let _ = tx.send(action);
        }
    }

    fn set_status<S: Into<String>>(&mut self, s: S) {
        self.status = s.into();
    }

    fn set_mode(&mut self, mode: InputMode) {
        self.mode = mode;
        self.send(Action::SetEditing(mode != InputMode::Normal));
    }

    fn current_tab(&self) -> Tab {
        Tab::ALL[self.tab_index]
    }

    fn settings_keys(&self) -> Vec<String> {
        self.archive
            .settings
            .as_ref()
            .map(|s| s.to_property_map().keys().cloned().collect())
            .unwrap_or_default()
    }

    fn plugin_keys(&self) -> Vec<String> {
        self.archive.plugins.keys().cloned().collect()
    }

    fn filter(&self) -> &str {
        &self.filters[self.tab_index]
    }

    fn filter_is_active(&self) -> bool {
        !self.filter().trim().is_empty()
    }

    /// Number of items on the current tab before filtering.
    fn total_len(&self) -> usize {
        match self.current_tab() {
            Tab::Overview => 0,
            Tab::Settings => self.settings_keys().len(),
            Tab::Subscriptions => self.archive.subscriptions.len(),
            Tab::Groups => self.archive.subscription_groups.len(),
            Tab::History => self.archive.history.len(),
            Tab::Playlists => self.archive.playlists.len(),
            Tab::Plugins => self.archive.plugins.len(),
            Tab::Videos => self.archive.cache_videos.len(),
            Tab::Channels => self.archive.cache_channels.len(),
        }
    }

    /// Text searched by the incremental filter for one archive item.
    fn item_haystack(&self, index: usize) -> String {
        match self.current_tab() {
            Tab::Overview => String::new(),
            Tab::Settings => self.settings_keys().get(index).cloned().unwrap_or_default(),
            Tab::Subscriptions => self
                .archive
                .subscriptions
                .get(index)
                .cloned()
                .unwrap_or_default(),
            Tab::Groups => self
                .archive
                .subscription_groups
                .get(index)
                .map(|g| g.name.clone())
                .unwrap_or_default(),
            Tab::History => self
                .archive
                .history
                .get(index)
                .map(|h| format!("{} {}", h.title, h.url))
                .unwrap_or_default(),
            Tab::Playlists => self
                .archive
                .playlists
                .get(index)
                .cloned()
                .unwrap_or_default(),
            Tab::Plugins => {
                let keys = self.plugin_keys();
                match keys.get(index) {
                    Some(key) => format!(
                        "{key} {}",
                        self.archive.plugins.get(key).cloned().unwrap_or_default()
                    ),
                    None => String::new(),
                }
            }
            Tab::Videos => self
                .archive
                .cache_videos
                .get(index)
                .map(|v| {
                    let mut haystack = v.name.clone().unwrap_or_default();
                    if let Some(author) = v.author.as_ref().and_then(|a| a.name.as_ref()) {
                        haystack.push(' ');
                        haystack.push_str(author);
                    }
                    haystack
                })
                .unwrap_or_default(),
            Tab::Channels => self
                .archive
                .cache_channels
                .get(index)
                .and_then(|c| c.name.clone())
                .unwrap_or_default(),
        }
    }

    /// Archive indices visible on the current tab, in display order.
    fn visible_indices(&self) -> Vec<usize> {
        let total = self.total_len();
        let needle = self.filter().trim().to_lowercase();
        let mut indices: Vec<usize> = if needle.is_empty() {
            (0..total).collect()
        } else {
            (0..total)
                .filter(|&index| self.item_haystack(index).to_lowercase().contains(&needle))
                .collect()
        };

        match self.sort_modes[self.tab_index] {
            SortMode::Archive => {}
            mode => {
                let mut keyed: Vec<(String, usize)> = indices
                    .into_iter()
                    .map(|index| (self.item_haystack(index).to_lowercase(), index))
                    .collect();
                match mode {
                    SortMode::Ascending => keyed.sort_by(|a, b| a.0.cmp(&b.0)),
                    SortMode::Descending => keyed.sort_by(|a, b| b.0.cmp(&a.0)),
                    SortMode::Archive => {}
                }
                indices = keyed.into_iter().map(|(_, index)| index).collect();
            }
        }
        indices
    }

    fn list_len(&self) -> usize {
        self.visible_indices().len()
    }

    /// Archive index of the selected row, mapping through the filter.
    fn selected(&self) -> Option<usize> {
        let position = self.list_state.selected()?;
        self.visible_indices().get(position).copied()
    }

    /// Select an archive index even when a filter is active.
    fn select_real(&mut self, index: usize) {
        let visible = self.visible_indices();
        if let Some(position) = visible.iter().position(|&i| i == index) {
            self.list_state.select(Some(position));
        } else if visible.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state
                .select(Some(visible.len().saturating_sub(1)));
        }
        self.detail_scroll = 0;
    }

    fn clear_filter(&mut self) {
        self.filters[self.tab_index].clear();
        self.reset_list();
    }

    fn push_undo(&mut self) {
        self.record_undo(UndoStep {
            archive: self.archive.clone(),
            dirty: self.dirty,
        });
    }

    fn record_undo(&mut self, step: UndoStep) {
        if self.undo.len() == UNDO_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(step);
    }

    fn reset_list(&mut self) {
        self.list_state = ListState::default();
        if self.list_len() > 0 {
            self.list_state.select(Some(0));
        } else {
            self.list_state.select(None);
        }
        self.detail_scroll = 0;
    }

    fn move_down(&mut self) {
        let len = self.list_len();
        if len == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1).min(len - 1),
            None => 0,
        };
        self.list_state.select(Some(i));
        self.detail_scroll = 0;
    }

    fn move_up(&mut self) {
        let len = self.list_len();
        if len == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.list_state.select(Some(i));
        self.detail_scroll = 0;
    }

    fn begin_edit(&mut self, edit: EditState) {
        self.edit = Some(edit);
        self.set_mode(InputMode::Editing);
    }

    fn end_edit(&mut self) {
        self.edit = None;
        if self.group_editor.is_some() {
            self.set_mode(InputMode::GroupEditor);
        } else if self.prop_editor.is_some() {
            self.set_mode(InputMode::PropertyList);
        } else {
            self.set_mode(InputMode::Normal);
        }
    }
}

impl Explorer {}

#[cfg(test)]
mod tests;
