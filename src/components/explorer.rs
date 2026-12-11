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
        CachedChannel, CachedVideo, ExportArchive, HistoryEntry, SubscriptionGroup,
        format_plugin_setting_value, format_setting_value, parse_plugin_setting_value,
        parse_setting_value,
    },
    theme::{Theme, ThemeName},
    tui::Event,
};
mod component;
mod view;

mod editor;
mod groups;
mod properties;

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
    Filter,
    PruneMenu,
    PruneInput,
    MergeInput,
    SaveAsInput,
    Help,
    ConfigMenu,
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
            Self::PluginSettings(id) => format!("plugin settings for {}", truncate(id, 24)),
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
}

impl Explorer {
    pub fn new(archive: ExportArchive, path: PathBuf) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        let unparsed = archive.unparsed_count();
        let mut explorer = Self {
            command_tx: None,
            config: Config::default(),
            archive,
            path,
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

    fn undo(&mut self) {
        let Some(step) = self.undo.pop_back() else {
            self.set_status("Nothing to undo.");
            return;
        };
        self.archive = step.archive;
        self.dirty = step.dirty;
        self.reset_list();
        self.prop_editor = None;
        self.group_editor = None;
        self.pending_delete = None;
        self.pending_discard = None;
        self.set_mode(InputMode::Normal);
        let remaining = self.undo.len();
        self.set_status(format!(
            "Undid last change ({remaining} more undo step(s) available)."
        ));
    }

    fn cycle_sort(&mut self) {
        if self.current_tab() == Tab::Overview {
            self.set_status("Overview has no list to sort.");
            return;
        }
        let previous = self.selected();
        let mode = self.sort_modes[self.tab_index].next();
        self.sort_modes[self.tab_index] = mode;
        self.reset_list();
        if let Some(index) = previous {
            self.select_real(index);
        }
        self.set_status(match mode {
            SortMode::Archive => "Sort: archive order.",
            SortMode::Ascending => "Sort: ascending by label.",
            SortMode::Descending => "Sort: descending by label.",
        });
    }

    /// Duplicate URLs that dedupe would remove on the current tab.
    fn duplicate_url_count(&self) -> usize {
        match self.current_tab() {
            Tab::Subscriptions => duplicate_strings(&self.archive.subscriptions),
            Tab::History => duplicate_history_urls(&self.archive.history),
            Tab::Groups => self
                .archive
                .subscription_groups
                .iter()
                .map(|group| duplicate_strings(&group.urls))
                .sum(),
            _ => 0,
        }
    }

    fn dedupe_urls(&mut self) -> usize {
        match self.current_tab() {
            Tab::Subscriptions => dedupe_strings(&mut self.archive.subscriptions),
            Tab::History => dedupe_history(&mut self.archive.history),
            Tab::Groups => {
                let now = now_unix();
                let mut removed = 0;
                for group in &mut self.archive.subscription_groups {
                    let dropped = dedupe_strings(&mut group.urls);
                    if dropped > 0 {
                        group.last_change = now;
                        removed += dropped;
                    }
                }
                removed
            }
            _ => 0,
        }
    }

    fn start_dedupe(&mut self) {
        let duplicates = self.duplicate_url_count();
        if duplicates == 0 {
            self.set_status("No duplicate URLs on this tab.");
            return;
        }
        self.pending_delete = Some(DeleteTarget::Duplicates);
        self.set_mode(InputMode::ConfirmDelete);
        self.set_status(format!("Remove {duplicates} duplicate URL(s)? (y/n)"));
    }

    fn apply_dedupe(&mut self) {
        let duplicates = self.duplicate_url_count();
        self.pending_delete = None;
        if duplicates == 0 {
            self.set_mode(InputMode::Normal);
            self.set_status("No duplicate URLs found.");
            return;
        }
        self.push_undo();
        let removed = self.dedupe_urls();
        self.dirty = true;
        self.reset_list();
        self.set_mode(InputMode::Normal);
        self.set_status(format!(
            "Removed {removed} duplicate URL(s). Press u to undo."
        ));
    }

    fn open_prune_menu(&mut self) {
        if self.current_tab() != Tab::History {
            self.set_status("Prune is available on the History tab.");
            return;
        }
        if self.archive.history.is_empty() {
            self.set_status("History is empty.");
            return;
        }
        self.prune = None;
        self.prune_selected = 0;
        self.set_mode(InputMode::PruneMenu);
        self.set_status("Prune history: ↑/↓ select, Enter choose, Esc cancel.");
    }

    fn handle_prune_menu_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.set_mode(InputMode::Normal);
                self.set_status("Prune cancelled.");
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.prune_selected = self.prune_selected.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.prune_selected = (self.prune_selected + 1).min(PruneMode::ALL.len() - 1);
            }
            KeyCode::Enter => self.start_prune_input(),
            _ => {}
        }
    }

    fn start_prune_input(&mut self) {
        let mode = PruneMode::ALL[self.prune_selected.min(PruneMode::ALL.len() - 1)];
        self.prune = Some(PruneState {
            mode,
            buffer: String::new(),
        });
        self.set_mode(InputMode::PruneInput);
        self.set_status(match mode {
            PruneMode::OlderThanDays => {
                "Delete history older than how many days? Type a number, Enter next, Esc back."
            }
            PruneMode::KeepLast => {
                "Keep how many newest history entries? Type a number, Enter next, Esc back."
            }
        });
    }

    fn handle_prune_input_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.prune = None;
                self.set_mode(InputMode::PruneMenu);
                self.set_status("Prune history: ↑/↓ select, Enter choose, Esc cancel.");
            }
            KeyCode::Backspace => {
                if let Some(prune) = &mut self.prune {
                    prune.buffer.pop();
                }
            }
            KeyCode::Char(c) if c.is_ascii_digit() => {
                if let Some(prune) = &mut self.prune {
                    prune.buffer.push(c);
                }
            }
            KeyCode::Enter => self.start_prune_confirm(),
            _ => {}
        }
    }

    fn start_prune_confirm(&mut self) {
        let Some(state) = self.prune.take() else {
            return;
        };
        match state.buffer.trim().parse::<usize>() {
            Ok(value) if value > 0 => {
                let count = self.history_prune_count(state.mode, value);
                if count == 0 {
                    self.set_mode(InputMode::PruneMenu);
                    self.set_status("No history entries match that rule.");
                } else {
                    self.pending_delete = Some(DeleteTarget::HistoryPrune {
                        mode: state.mode,
                        value,
                    });
                    self.set_mode(InputMode::ConfirmDelete);
                    self.set_status(format!("Delete {count} history entries? (y/n)"));
                }
            }
            _ => {
                self.prune = Some(state);
                self.set_status("Enter a positive whole number.");
            }
        }
    }

    /// Oldest datetime that survives a prune, or `None` when nothing would be
    /// removed.
    fn history_prune_cutoff(&self, mode: PruneMode, value: usize) -> Option<i64> {
        let history = &self.archive.history;
        match mode {
            PruneMode::OlderThanDays => {
                let seconds = i64::try_from(value)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(86_400);
                Some(now_unix().saturating_sub(seconds))
            }
            PruneMode::KeepLast => {
                if value == 0 || value >= history.len() {
                    return None;
                }
                let mut datetimes: Vec<i64> = history.iter().map(|h| h.datetime).collect();
                datetimes.sort_unstable_by(|a, b| b.cmp(a));
                Some(datetimes[value - 1])
            }
        }
    }

    fn history_prune_count(&self, mode: PruneMode, value: usize) -> usize {
        let Some(cutoff) = self.history_prune_cutoff(mode, value) else {
            return 0;
        };
        self.archive
            .history
            .iter()
            .filter(|entry| entry.datetime < cutoff)
            .count()
    }

    fn apply_history_prune(&mut self, mode: PruneMode, value: usize) {
        let Some(cutoff) = self.history_prune_cutoff(mode, value) else {
            self.pending_delete = None;
            self.set_mode(InputMode::Normal);
            self.set_status("No history entries matched.");
            return;
        };
        let count = self.history_prune_count(mode, value);
        self.pending_delete = None;
        if count == 0 {
            self.set_mode(InputMode::Normal);
            self.set_status("No history entries matched.");
            return;
        }
        self.push_undo();
        self.archive
            .history
            .retain(|entry| entry.datetime >= cutoff);
        self.dirty = true;
        self.reset_list();
        self.set_mode(InputMode::Normal);
        self.set_status(format!("Deleted {count} history entries. Press u to undo."));
    }

    fn open_merge_prompt(&mut self) {
        self.merge_buffer.clear();
        self.set_mode(InputMode::MergeInput);
        self.set_status(
            "Merge from another export: type a .zip/.ezip path, Enter merge, Esc cancel.",
        );
    }

    fn handle_merge_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.merge_buffer.clear();
                self.set_mode(InputMode::Normal);
                self.set_status("Merge cancelled.");
            }
            KeyCode::Backspace => {
                self.merge_buffer.pop();
            }
            KeyCode::Enter => self.apply_merge(),
            KeyCode::Char(c) => self.merge_buffer.push(c),
            _ => {}
        }
    }

    fn apply_merge(&mut self) {
        let raw = self.merge_buffer.trim().to_string();
        if raw.is_empty() {
            self.set_status("Type a path to another export archive first.");
            return;
        }
        let path = expand_tilde(&raw);
        if path == self.path {
            self.set_status("That is the archive already open.");
            return;
        }
        let other = match ExportArchive::load(&path) {
            Ok(other) => other,
            Err(e) => {
                self.set_status(format!("Merge failed: {e}"));
                return;
            }
        };
        let (merged, report) = merge_archive(&self.archive, &other);
        self.set_mode(InputMode::Normal);
        self.merge_buffer.clear();
        if report.total() == 0 {
            self.set_status(report.summary(&path));
            return;
        }
        self.push_undo();
        self.archive = merged;
        self.dirty = true;
        self.reset_list();
        self.set_status(format!("{} Press u to undo.", report.summary(&path)));
    }

    /// Video URLs that the archive still references: history entries and the
    /// URL lines of each playlist reconstruction string.
    fn referenced_video_urls(&self) -> HashSet<String> {
        let mut refs: HashSet<String> = self
            .archive
            .history
            .iter()
            .map(|entry| entry.url.trim().to_string())
            .filter(|url| !url.is_empty())
            .collect();
        for playlist in &self.archive.playlists {
            for line in playlist.lines().skip(1) {
                let url = line.trim();
                if !url.is_empty() && !url.starts_with("__CACHE:") {
                    refs.insert(url.to_string());
                }
            }
        }
        refs
    }

    /// Channel URLs that the archive still references: subscriptions and
    /// subscription-group URLs.
    fn referenced_channel_urls(&self) -> HashSet<String> {
        self.archive
            .subscriptions
            .iter()
            .chain(
                self.archive
                    .subscription_groups
                    .iter()
                    .flat_map(|group| group.urls.iter()),
            )
            .map(|url| url.trim().to_string())
            .filter(|url| !url.is_empty())
            .collect()
    }

    /// `(orphan videos, orphan channels)` currently in the caches.
    fn orphan_cache_counts(&self) -> (usize, usize) {
        let videos = self.referenced_video_urls();
        let channels = self.referenced_channel_urls();
        (
            self.archive
                .cache_videos
                .iter()
                .filter(|video| !video_is_referenced(video, &videos))
                .count(),
            self.archive
                .cache_channels
                .iter()
                .filter(|channel| !channel_is_referenced(channel, &channels))
                .count(),
        )
    }

    fn start_cache_rebuild(&mut self) {
        let (videos, channels) = self.orphan_cache_counts();
        if videos == 0 && channels == 0 {
            self.set_status("Caches already match the archive; nothing to drop.");
            return;
        }
        self.pending_delete = Some(DeleteTarget::CacheOrphans { videos, channels });
        self.set_mode(InputMode::ConfirmDelete);
        self.set_status(format!(
            "Drop {videos} orphan video(s) and {channels} orphan channel(s)? (y/n)"
        ));
    }

    fn apply_cache_rebuild(&mut self) {
        self.pending_delete = None;
        let (videos_before, channels_before) = self.orphan_cache_counts();
        if videos_before == 0 && channels_before == 0 {
            self.set_mode(InputMode::Normal);
            self.set_status("Caches already match the archive; nothing to drop.");
            return;
        }
        self.push_undo();
        let video_urls = self.referenced_video_urls();
        let channel_urls = self.referenced_channel_urls();
        self.archive
            .cache_videos
            .retain(|video| video_is_referenced(video, &video_urls));
        self.archive
            .cache_channels
            .retain(|channel| channel_is_referenced(channel, &channel_urls));
        self.dirty = true;
        self.reset_list();
        self.set_mode(InputMode::Normal);
        self.set_status(format!(
            "Rebuilt caches: dropped {videos_before} video(s) and {channels_before} channel(s). Press u to undo."
        ));
    }

    fn handle_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.clear_filter();
                self.set_mode(InputMode::Normal);
                self.set_status("Filter cleared.");
            }
            KeyCode::Enter => {
                self.set_mode(InputMode::Normal);
                self.set_status(format!(
                    "Filter applied: {} ({} of {}).",
                    self.filter(),
                    self.list_len(),
                    self.total_len()
                ));
            }
            KeyCode::Backspace => {
                self.filters[self.tab_index].pop();
                self.reset_list();
            }
            KeyCode::Char(c) => {
                self.filters[self.tab_index].push(c);
                self.reset_list();
            }
            _ => {}
        }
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

    fn save(&mut self, force: bool) {
        let unparsed = self.archive.unparsed_count();
        if unparsed > 0 && !force {
            self.set_status(format!(
                "{unparsed} unparsed item(s) kept as-is; press Ctrl-S to save anyway or r to reload."
            ));
            return;
        }
        match self.archive.save(&self.path) {
            Ok(()) => {
                self.dirty = false;
                self.undo.clear();
                if unparsed > 0 {
                    self.set_status(format!(
                        "Saved to {} (unparsed data preserved verbatim)",
                        self.path.display()
                    ));
                } else {
                    self.set_status(format!("Saved to {}", self.path.display()));
                }
            }
            Err(e) => {
                self.set_status(format!("Save failed: {e}"));
                self.send(Action::Error(format!("Save failed: {e}")));
            }
        }
    }

    fn open_save_as_prompt(&mut self) {
        self.save_as_buffer = self.path.display().to_string();
        self.set_mode(InputMode::SaveAsInput);
        self.set_status("Save as: edit the path, Enter save, Ctrl-U clear, Esc cancel.");
    }

    fn handle_save_as_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.save_as_buffer.clear();
                self.set_mode(InputMode::Normal);
                self.set_status("Save as cancelled.");
            }
            KeyCode::Backspace => {
                self.save_as_buffer.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.save_as_buffer.clear();
            }
            KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.apply_save_as(true);
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.save_as_buffer.push(c);
            }
            KeyCode::Enter => self.apply_save_as(false),
            _ => {}
        }
    }

    fn apply_save_as(&mut self, force: bool) {
        let raw = self.save_as_buffer.trim().to_string();
        if raw.is_empty() {
            self.set_status("Type a path to save to first.");
            return;
        }
        let path = expand_tilde(&raw);
        let unparsed = self.archive.unparsed_count();
        if unparsed > 0 && !force {
            self.set_status(format!(
                "{unparsed} unparsed item(s) kept as-is; press Ctrl-S to save anyway or Esc to cancel."
            ));
            return;
        }
        let previous = self.path.clone();
        match self.archive.save(&path) {
            Ok(()) => {
                self.path = path.clone();
                self.dirty = false;
                self.undo.clear();
                self.save_as_buffer.clear();
                self.set_mode(InputMode::Normal);
                let preserved = if unparsed > 0 {
                    " (unparsed data preserved verbatim)"
                } else {
                    ""
                };
                if path == previous {
                    self.set_status(format!("Saved to {}{preserved}", path.display()));
                } else {
                    self.set_status(format!(
                        "Saved to {}{preserved}; now editing this file.",
                        path.display()
                    ));
                }
            }
            Err(e) => {
                self.set_status(format!("Save failed: {e}"));
                self.send(Action::Error(format!("Save failed: {e}")));
            }
        }
    }

    fn request_discard(&mut self, target: DiscardTarget) {
        self.pending_discard = Some(target);
        self.set_mode(InputMode::ConfirmDiscard);
        self.set_status(match target {
            DiscardTarget::Quit => {
                "Unsaved changes. Press y to quit without saving, n or Esc to stay."
            }
            DiscardTarget::Reload => {
                "Unsaved changes. Press y to reload and discard them, n or Esc to cancel."
            }
        });
    }

    fn confirm_discard(&mut self) {
        let target = self.pending_discard.take();
        self.set_mode(InputMode::Normal);
        match target {
            Some(DiscardTarget::Quit) => self.send(Action::ForceQuit),
            Some(DiscardTarget::Reload) => self.reload(),
            None => {}
        }
    }

    fn reload(&mut self) {
        match ExportArchive::load(&self.path) {
            Ok(a) => {
                self.archive = a;
                self.dirty = false;
                self.undo.clear();
                self.reset_list();
                self.prop_editor = None;
                self.group_editor = None;
                self.pending_delete = None;
                self.pending_discard = None;
                self.set_mode(InputMode::Normal);
                self.set_status("Reloaded from disk.");
            }
            Err(e) => self.set_status(format!("Reload failed: {e}")),
        }
    }
}

impl Explorer {
    fn handle_paste(&mut self, text: &str) {
        match self.mode {
            InputMode::Editing => {
                let multiline = self.edit.as_ref().is_some_and(|edit| {
                    matches!(
                        edit.kind,
                        EditKind::Playlist | EditKind::VideoJson | EditKind::ChannelJson
                    )
                });
                let Some(paste) = sanitize_paste(text, multiline, false) else {
                    self.set_status("Paste was not inserted: this field accepts one line.");
                    return;
                };
                if let Some(edit) = &mut self.edit {
                    edit.buffer.push_str(&paste);
                }
            }
            InputMode::Filter => {
                if let Some(paste) = sanitize_paste(text, true, true) {
                    self.filters[self.tab_index].push_str(&paste);
                    self.reset_list();
                }
            }
            InputMode::MergeInput => {
                if let Some(paste) = sanitize_paste(text, false, false) {
                    self.merge_buffer.push_str(&paste);
                } else {
                    self.set_status("Paste one archive path at a time.");
                }
            }
            InputMode::SaveAsInput => {
                if let Some(paste) = sanitize_paste(text, false, false) {
                    self.save_as_buffer.push_str(&paste);
                } else {
                    self.set_status("Paste one save path at a time.");
                }
            }
            InputMode::PruneInput => {
                if let Some(prune) = &mut self.prune {
                    prune
                        .buffer
                        .extend(text.chars().filter(char::is_ascii_digit));
                }
            }
            _ => {}
        }
    }

    fn handle_mouse_wheel(&mut self, mouse: MouseEvent) {
        let down = match mouse.kind {
            MouseEventKind::ScrollUp => false,
            MouseEventKind::ScrollDown => true,
            _ => return,
        };
        let position = Position::new(mouse.column, mouse.row);
        let inside = |region: Option<Rect>| region.is_some_and(|area| area.contains(position));

        match self.mode {
            InputMode::Normal => {
                if inside(self.mouse_regions.list) {
                    if down {
                        self.move_down();
                    } else {
                        self.move_up();
                    }
                } else if inside(self.mouse_regions.detail) || inside(self.mouse_regions.overview) {
                    self.detail_scroll = scroll_offset(self.detail_scroll, down, 1);
                }
            }
            InputMode::Help if inside(self.mouse_regions.help) => {
                self.help_scroll = scroll_offset(self.help_scroll, down, 1);
            }
            InputMode::PropertyList => {
                if inside(self.mouse_regions.property_list) {
                    if down {
                        self.prop_move_down();
                    } else {
                        self.prop_move_up();
                    }
                } else if inside(self.mouse_regions.property_detail)
                    && let Some(state) = &mut self.prop_editor
                {
                    state.detail_scroll = scroll_offset(state.detail_scroll, down, 1);
                }
            }
            InputMode::GroupEditor => {
                if inside(self.mouse_regions.group_list) {
                    if down {
                        self.group_move_down();
                    } else {
                        self.group_move_up();
                    }
                } else if inside(self.mouse_regions.group_detail)
                    && let Some(state) = &mut self.group_editor
                {
                    state.detail_scroll = scroll_offset(state.detail_scroll, down, 1);
                }
            }
            _ => {}
        }
    }
}

fn scroll_offset(offset: u16, down: bool, amount: u16) -> u16 {
    if down {
        offset.saturating_add(amount)
    } else {
        offset.saturating_sub(amount)
    }
}

/// Paste only printable text, preserving line breaks only in multiline fields.
/// CRLF and lone CR are normalized; tabs become two spaces in multiline input.
fn sanitize_paste(text: &str, multiline: bool, flatten_newlines: bool) -> Option<String> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if !multiline && !flatten_newlines && normalized.contains('\n') {
        return None;
    }
    let mut output = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            '\n' if flatten_newlines => output.push(' '),
            '\n' if multiline => output.push('\n'),
            '\t' if multiline => output.push_str("  "),
            c if c.is_control() => {}
            c => output.push(c),
        }
    }
    Some(output)
}

fn video_is_referenced(video: &CachedVideo, referenced: &HashSet<String>) -> bool {
    [video.url.as_deref(), video.share_url.as_deref()]
        .into_iter()
        .flatten()
        .any(|url| referenced.contains(url.trim()))
}

fn channel_is_referenced(channel: &CachedChannel, referenced: &HashSet<String>) -> bool {
    channel
        .url
        .as_deref()
        .is_some_and(|url| referenced.contains(url.trim()))
        || channel
            .url_alternatives
            .iter()
            .any(|alt| referenced.contains(alt.trim()))
}

fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(home) = std::env::var_os("HOME") {
        if trimmed == "~" {
            return PathBuf::from(home);
        }
        if let Some(rest) = trimmed.strip_prefix("~/") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(trimmed)
}

fn group_merge_key(group: &SubscriptionGroup) -> String {
    if group.id.trim().is_empty() {
        format!("name:{}", group.name.trim().to_lowercase())
    } else {
        format!("id:{}", group.id.trim())
    }
}

fn merge_string_list(
    target: &mut Vec<String>,
    seen: &mut HashSet<String>,
    source: &[String],
) -> usize {
    let mut added = 0;
    for item in source {
        let value = item.trim();
        if !value.is_empty() && seen.insert(value.to_string()) {
            target.push(value.to_string());
            added += 1;
        }
    }
    added
}

/// Merge subscriptions, playlists, and subscription groups, skipping entries
/// the target already has.
fn merge_archive(target: &ExportArchive, source: &ExportArchive) -> (ExportArchive, MergeReport) {
    let mut merged = target.clone();
    let mut report = MergeReport::default();

    let mut seen_subscriptions: HashSet<String> = merged
        .subscriptions
        .iter()
        .map(|url| url.trim().to_string())
        .collect();
    report.subscriptions = merge_string_list(
        &mut merged.subscriptions,
        &mut seen_subscriptions,
        &source.subscriptions,
    );

    let mut seen_playlists: HashSet<String> = merged
        .playlists
        .iter()
        .map(|playlist| playlist.trim().to_string())
        .collect();
    report.playlists = merge_string_list(
        &mut merged.playlists,
        &mut seen_playlists,
        &source.playlists,
    );

    let mut indices: std::collections::HashMap<String, usize> = merged
        .subscription_groups
        .iter()
        .enumerate()
        .map(|(index, group)| (group_merge_key(group), index))
        .collect();
    let now = now_unix();
    for group in &source.subscription_groups {
        let key = group_merge_key(group);
        if let Some(&index) = indices.get(&key) {
            let existing = &mut merged.subscription_groups[index];
            let mut seen: HashSet<String> = existing
                .urls
                .iter()
                .map(|url| url.trim().to_string())
                .collect();
            let added = merge_string_list(&mut existing.urls, &mut seen, &group.urls);
            if added > 0 {
                existing.last_change = now;
                report.updated_groups += 1;
                report.group_urls += added;
            }
        } else {
            let mut incoming = group.clone();
            let mut seen = HashSet::new();
            incoming.urls.retain(|url| {
                let value = url.trim();
                !value.is_empty() && seen.insert(value.to_string())
            });
            indices.insert(key, merged.subscription_groups.len());
            report.new_groups += 1;
            report.group_urls += incoming.urls.len();
            merged.subscription_groups.push(incoming);
        }
    }

    (merged, report)
}

fn duplicate_strings(items: &[String]) -> usize {
    let mut seen = HashSet::new();
    items
        .iter()
        .filter(|item| !seen.insert(item.trim().to_string()))
        .count()
}

fn dedupe_strings(items: &mut Vec<String>) -> usize {
    let before = items.len();
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.trim().to_string()));
    before - items.len()
}

fn duplicate_history_urls(items: &[HistoryEntry]) -> usize {
    let mut seen = HashSet::new();
    items
        .iter()
        .filter(|entry| !seen.insert(entry.url.trim().to_string()))
        .count()
}

fn dedupe_history(items: &mut Vec<HistoryEntry>) -> usize {
    let before = items.len();
    let mut seen = HashSet::new();
    items.retain(|entry| seen.insert(entry.url.trim().to_string()));
    before - items.len()
}

fn truncate(s: &str, max: usize) -> String {
    let s = s.replace('\n', " ");
    let count = s.chars().count();
    if count <= max {
        return s;
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn new_group_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("group-{nanos:x}-{:x}", std::process::id())
}

fn summarize_image(image: &Option<Value>) -> String {
    match image {
        None => "none".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::Object(map)) => {
            if let Some(preset) = map.get("presetName").and_then(|v| v.as_str()) {
                format!("preset: {preset}")
            } else if let Some(url) = map.get("url").and_then(|v| v.as_str()) {
                format!("url: {}", truncate(url, 40))
            } else if let Some(sub) = map.get("subscriptionUrl").and_then(|v| v.as_str()) {
                format!("subscriptionUrl: {}", truncate(sub, 36))
            } else {
                format!("object ({} keys)", map.len())
            }
        }
        Some(v) => truncate(&v.to_string(), 50),
    }
}

#[cfg(test)]
mod tests;
