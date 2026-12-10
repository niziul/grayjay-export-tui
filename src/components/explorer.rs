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

    fn start_add(&mut self) {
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

    fn start_edit(&mut self) {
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

    fn start_delete(&mut self) {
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

    fn apply_delete(&mut self) {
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

    // ---- Group editor ----

    fn open_group_editor(&mut self, group_index: usize) {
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

    fn group_item_count(&self) -> usize {
        let Some(ge) = &self.group_editor else {
            return 0;
        };
        let Some(g) = self.archive.subscription_groups.get(ge.group_index) else {
            return 0;
        };
        // 0: name, 1: id (readonly), 2: image (readonly), 3: url count (readonly), 4+: urls
        4 + g.urls.len()
    }

    fn group_move_down(&mut self) {
        let len = self.group_item_count();
        if len == 0 {
            return;
        }
        if let Some(ge) = &mut self.group_editor {
            ge.selected = (ge.selected + 1).min(len - 1);
            ge.detail_scroll = 0;
        }
    }

    fn group_move_up(&mut self) {
        let len = self.group_item_count();
        if len == 0 {
            return;
        }
        if let Some(ge) = &mut self.group_editor {
            ge.selected = ge.selected.saturating_sub(1);
            ge.detail_scroll = 0;
        }
    }

    fn start_group_add_url(&mut self) {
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

    fn start_group_edit_selected(&mut self) {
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

    fn start_group_delete_selected(&mut self) {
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

    fn apply_delete_group_url(&mut self) {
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

    fn handle_group_editor_key(&mut self, key: KeyEvent) {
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

    // ---- Plugin settings property editor (modal) ----

    fn open_plugin_prop_editor(&mut self) {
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

    fn prop_list_len(&self) -> usize {
        self.prop_editor
            .as_ref()
            .map(|p| p.keys(&self.archive).len())
            .unwrap_or(0)
    }

    fn prop_move_down(&mut self) {
        let len = self.prop_list_len();
        if len == 0 {
            return;
        }
        if let Some(p) = &mut self.prop_editor {
            p.selected = (p.selected + 1).min(len - 1);
            p.detail_scroll = 0;
        }
    }

    fn prop_move_up(&mut self) {
        let len = self.prop_list_len();
        if len == 0 {
            return;
        }
        if let Some(p) = &mut self.prop_editor {
            p.selected = p.selected.saturating_sub(1);
            p.detail_scroll = 0;
        }
    }

    fn start_prop_add(&mut self) {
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

    fn start_prop_edit(&mut self) {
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

    fn start_prop_delete(&mut self) {
        if self.prop_list_len() == 0 {
            self.set_status("No property selected.");
            return;
        }
        self.pending_delete = Some(DeleteTarget::Property);
        self.set_mode(InputMode::ConfirmDelete);
        self.set_status("Delete selected property? (y/n)");
    }

    fn apply_delete_prop(&mut self) {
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

    fn handle_property_list_key(&mut self, key: KeyEvent) {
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

    // ---- Edit application ----

    fn apply_edit(&mut self, mut edit: EditState) -> Result<String, String> {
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

    fn handle_edit_key(&mut self, key: KeyEvent) {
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

    fn try_commit(&mut self) {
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

    // ---- Detail & overview ----

    fn detail_text(&self) -> Text<'static> {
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

    fn overview_text(&self) -> Text<'static> {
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

    fn draw_banner(&self, frame: &mut Frame, area: Rect, theme: Theme) {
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

    fn help_text(&self) -> Text<'static> {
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

    fn config_detail_text(&self) -> Text<'static> {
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

    fn draw_help(&mut self, frame: &mut Frame, area: Rect) {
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

    fn draw_config_menu(&self, frame: &mut Frame, area: Rect) {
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

    fn draw_editor(&self, f: &mut Frame, area: Rect) {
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

    fn draw_confirm(&self, f: &mut Frame, area: Rect) {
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

    fn draw_confirm_discard(&self, f: &mut Frame, area: Rect) {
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

    fn draw_prune_menu(&self, f: &mut Frame, area: Rect) {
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

    fn draw_prune_input(&self, f: &mut Frame, area: Rect) {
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

    fn draw_path_prompt(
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

    fn draw_merge_input(&self, f: &mut Frame, area: Rect) {
        self.draw_path_prompt(
            f,
            area,
            " Merge export ",
            "Merge subscriptions, playlists, and groups from:",
            &self.merge_buffer,
            "Type a .zip/.ezip path (~ allowed) · Enter merge · Esc cancel",
        );
    }

    fn draw_save_as_input(&self, f: &mut Frame, area: Rect) {
        self.draw_path_prompt(
            f,
            area,
            " Save as ",
            "Write the archive to:",
            &self.save_as_buffer,
            "Type a .zip/.ezip path (~ allowed) · Enter save · Ctrl-U clear · Esc cancel",
        );
    }

    fn draw_filter(&self, f: &mut Frame, area: Rect) {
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

    fn draw_property_editor(&mut self, frame: &mut Frame, area: Rect) {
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

    fn draw_group_editor(&mut self, frame: &mut Frame, area: Rect) {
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
            InputMode::Normal => {}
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

            let list = List::new(items)
                .block(Block::default().borders(Borders::ALL).title(title))
                .highlight_style(
                    Style::default()
                        .bg(theme.selected_bg)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("▶ ");
            frame.render_stateful_widget(list, body[0], &mut self.list_state);

            let detail = Paragraph::new(self.detail_text())
                .block(Block::default().borders(Borders::ALL).title(" Detail "))
                .wrap(Wrap { trim: false })
                .scroll((self.detail_scroll, 0));
            frame.render_widget(detail, body[1]);
        }

        let section_help = match self.current_tab() {
            Tab::Plugins => "a add · e edit · p plugin settings · x delete",
            Tab::Settings => "a add · e edit · x delete properties",
            Tab::Groups => "a new group · e/Enter group editor · x delete",
            Tab::History => "a add · e/Enter edit · x delete · p prune",
            _ => "a add · e/Enter edit · x delete",
        };
        let help = format!(
            " ←/→ sections · ↑/↓ select · / filter · {section_help} · u undo · o sort · d dedupe · m merge · R caches · s save · S save as · r reload · c config · t theme · ? help · q quit "
        );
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
            InputMode::PropertyList => self.draw_property_editor(frame, area),
            InputMode::GroupEditor => self.draw_group_editor(frame, area),
            InputMode::Filter => self.draw_filter(frame, area),
            InputMode::PruneMenu => self.draw_prune_menu(frame, area),
            InputMode::PruneInput => self.draw_prune_input(frame, area),
            InputMode::MergeInput => self.draw_merge_input(frame, area),
            InputMode::SaveAsInput => self.draw_save_as_input(frame, area),
            InputMode::Help => self.draw_help(frame, area),
            InputMode::ConfigMenu => self.draw_config_menu(frame, area),
            InputMode::Normal => {}
        }

        Ok(())
    }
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

fn group_detail_text(g: &SubscriptionGroup, theme: Theme) -> Text<'static> {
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

fn group_editor_detail_text(g: &SubscriptionGroup, selected: usize, theme: Theme) -> Text<'static> {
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

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn text_string(text: &Text<'_>) -> String {
        text.lines
            .iter()
            .flat_map(|line| line.spans.iter().map(|span| span.content.as_ref()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn explorer_with_subscriptions() -> Explorer {
        let tab_index = Tab::ALL
            .iter()
            .position(|tab| *tab == Tab::Subscriptions)
            .unwrap();
        let mut explorer = Explorer {
            archive: ExportArchive {
                subscriptions: vec![
                    "https://youtube.com/@one".to_string(),
                    "https://youtube.com/@two".to_string(),
                    "https://peertube.example/@three".to_string(),
                ],
                ..Default::default()
            },
            tab_index,
            ..Default::default()
        };
        explorer.reset_list();
        explorer
    }

    fn mouse_event(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::empty(),
        }
    }

    #[test]
    fn paste_sanitization_preserves_text_but_drops_terminal_controls() {
        assert_eq!(
            sanitize_paste("alpha\r\n\tbeta\u{1b}", true, false),
            Some("alpha\n  beta".into())
        );
        assert_eq!(sanitize_paste("one\ntwo", false, false), None);
        assert_eq!(
            sanitize_paste("one\r\ntwo", true, true),
            Some("one two".into())
        );
    }

    #[test]
    fn paste_routes_to_filter_and_multiline_editor_only() {
        let mut explorer = explorer_with_subscriptions();
        explorer.mode = InputMode::Filter;
        explorer.handle_paste("two\nthree\u{1b}");
        assert_eq!(explorer.filters[explorer.tab_index], "two three");

        explorer.mode = InputMode::Editing;
        explorer.edit = Some(EditState {
            kind: EditKind::VideoJson,
            buffer: String::new(),
            is_new: false,
            temp: Vec::new(),
            index: None,
            aux: None,
            prompt: "Video JSON".into(),
        });
        explorer.handle_paste("{\r\n\t\"title\": \"hello\"\u{1b}\r\n}");
        assert_eq!(
            explorer.edit.as_ref().unwrap().buffer,
            "{\n  \"title\": \"hello\"\n}"
        );
    }

    #[test]
    fn path_prompts_reject_multiline_paste() {
        let mut explorer = Explorer {
            mode: InputMode::SaveAsInput,
            save_as_buffer: "existing.zip".into(),
            ..Default::default()
        };
        explorer.handle_paste("first.zip\nsecond.zip");
        assert_eq!(explorer.save_as_buffer, "existing.zip");
        assert!(explorer.status.contains("one save path"));
    }

    #[test]
    fn mouse_wheel_scrolls_only_the_pane_under_pointer() {
        let mut explorer = explorer_with_subscriptions();
        explorer.mouse_regions.list = Some(Rect::new(10, 5, 30, 20));
        explorer.mouse_regions.detail = Some(Rect::new(40, 5, 30, 20));

        explorer.handle_mouse_wheel(mouse_event(MouseEventKind::ScrollDown, 20, 10));
        assert_eq!(explorer.list_state.selected(), Some(1));

        explorer.handle_mouse_wheel(mouse_event(MouseEventKind::ScrollDown, 50, 10));
        assert_eq!(explorer.detail_scroll, 1);
        assert_eq!(explorer.list_state.selected(), Some(1));

        explorer.handle_mouse_wheel(mouse_event(MouseEventKind::ScrollDown, 80, 10));
        assert_eq!(explorer.detail_scroll, 1);
        assert_eq!(explorer.list_state.selected(), Some(1));
    }

    #[test]
    fn mouse_wheel_over_modal_never_scrolls_underlying_list() {
        let mut explorer = explorer_with_subscriptions();
        explorer.mode = InputMode::Help;
        explorer.mouse_regions.list = Some(Rect::new(10, 5, 30, 20));
        explorer.mouse_regions.help = Some(Rect::new(40, 5, 30, 20));

        explorer.handle_mouse_wheel(mouse_event(MouseEventKind::ScrollDown, 20, 10));
        assert_eq!(explorer.list_state.selected(), Some(0));
        explorer.handle_mouse_wheel(mouse_event(MouseEventKind::ScrollDown, 50, 10));
        assert_eq!(explorer.help_scroll, 1);
    }

    #[test]
    fn incremental_filter_narrows_the_current_tab() {
        let mut explorer = explorer_with_subscriptions();

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::Filter);

        for c in "TWO".chars() {
            explorer
                .handle_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::empty()))
                .unwrap();
        }

        assert_eq!(explorer.list_len(), 1);
        assert_eq!(explorer.selected(), Some(1));
        let rendered = rendered_text(&mut explorer);
        assert!(
            rendered.contains("1/3"),
            "filtered count missing: {rendered}"
        );
        assert!(rendered.contains("/TWO"), "query missing from title");

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()))
            .unwrap();

        assert_eq!(explorer.mode, InputMode::Normal);
        assert_eq!(explorer.list_len(), 3);
        assert!(!explorer.filter_is_active());
    }

    #[test]
    fn filter_is_per_tab_and_enter_keeps_the_query() {
        let mut explorer = explorer_with_subscriptions();
        explorer.filters[explorer.tab_index] = "peertube".to_string();
        explorer.reset_list();
        assert_eq!(explorer.list_len(), 1);
        assert_eq!(explorer.selected(), Some(2));

        explorer.tab_index = Tab::ALL
            .iter()
            .position(|tab| *tab == Tab::History)
            .unwrap();
        explorer.reset_list();
        assert_eq!(explorer.list_len(), 0, "history has no rows");
        assert!(!explorer.filter_is_active());

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::empty()))
            .unwrap();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::Normal);
    }

    #[test]
    fn undo_restores_a_deleted_item() {
        let mut explorer = explorer_with_subscriptions();
        let original = explorer.archive.subscriptions.clone();

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::empty()))
            .unwrap();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.archive.subscriptions.len(), 2);
        assert!(explorer.dirty);

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::empty()))
            .unwrap();

        assert_eq!(explorer.archive.subscriptions, original);
        assert!(!explorer.dirty, "undo back to the loaded state is clean");
        assert!(explorer.status.contains("Undid"));
    }

    #[test]
    fn undo_history_is_capped_at_twenty_steps() {
        let mut explorer = Explorer::default();
        for _ in 0..UNDO_LIMIT + 5 {
            explorer.push_undo();
            explorer
                .archive
                .subscriptions
                .push("https://example.com".into());
            explorer.dirty = true;
        }
        assert_eq!(explorer.undo.len(), UNDO_LIMIT);

        while !explorer.undo.is_empty() {
            explorer.undo();
        }
        assert_eq!(explorer.archive.subscriptions.len(), 5);

        explorer.undo();
        assert!(explorer.status.contains("Nothing to undo"));
    }

    #[test]
    fn saving_clears_the_undo_history() {
        let path = std::env::temp_dir().join(format!(
            "grayjay-export-tui-{}-undo-save.zip",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let mut explorer = explorer_with_subscriptions();
        explorer.path = path.clone();
        explorer.push_undo();
        explorer.archive.subscriptions.pop();
        explorer.dirty = true;

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::empty()))
            .unwrap();

        assert!(explorer.undo.is_empty(), "save discards undo history");
        assert!(!explorer.dirty);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sort_cycles_and_keeps_the_selected_item() {
        let mut explorer = explorer_with_subscriptions();
        assert_eq!(explorer.selected(), Some(0));

        explorer.cycle_sort();
        assert_eq!(explorer.visible_indices(), vec![2, 0, 1]);
        assert_eq!(explorer.selected(), Some(0), "selection follows the item");

        explorer.cycle_sort();
        assert_eq!(explorer.visible_indices(), vec![1, 0, 2]);

        explorer.cycle_sort();
        assert_eq!(explorer.visible_indices(), vec![0, 1, 2]);
    }

    #[test]
    fn dedupe_subscriptions_asks_then_removes_and_undoes() {
        let mut explorer = explorer_with_subscriptions();
        explorer.archive.subscriptions = vec![
            "https://a.example".to_string(),
            "https://b.example".to_string(),
            "https://a.example".to_string(),
            " https://b.example ".to_string(),
        ];
        explorer.reset_list();

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::ConfirmDelete);
        assert!(
            explorer.status.contains("2 duplicate"),
            "status: {}",
            explorer.status
        );

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(
            explorer.archive.subscriptions,
            vec!["https://a.example", "https://b.example"]
        );
        assert!(explorer.dirty);

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.archive.subscriptions.len(), 4);
        assert!(!explorer.dirty);
    }

    #[test]
    fn dedupe_cleans_urls_inside_groups() {
        let mut explorer = explorer_with_subscriptions();
        explorer.tab_index = Tab::ALL.iter().position(|tab| *tab == Tab::Groups).unwrap();
        explorer.archive.subscription_groups = vec![SubscriptionGroup {
            name: "Group".into(),
            urls: vec![
                "https://a.example".into(),
                "https://a.example".into(),
                "https://b.example".into(),
            ],
            ..Default::default()
        }];
        explorer.reset_list();

        assert_eq!(explorer.duplicate_url_count(), 1);
        explorer.apply_dedupe();

        assert_eq!(
            explorer.archive.subscription_groups[0].urls,
            vec!["https://a.example", "https://b.example"]
        );
        assert!(explorer.status.contains("Removed 1"));
    }

    #[test]
    fn merge_adds_new_items_and_skips_duplicates() {
        let mut explorer = explorer_with_subscriptions();
        explorer.archive.playlists = vec!["{\"id\":\"one\"}".to_string()];
        let source = ExportArchive {
            subscriptions: vec![
                "https://youtube.com/@one".into(),
                " https://new.example/@four ".into(),
                "https://new.example/@four".into(),
            ],
            playlists: vec!["{\"id\":\"one\"}".into(), "{\"id\":\"two\"}".into()],
            ..Default::default()
        };

        let (merged, report) = merge_archive(&explorer.archive, &source);

        assert_eq!(report.subscriptions, 1);
        assert_eq!(report.playlists, 1);
        assert_eq!(merged.subscriptions.len(), 4);
        assert_eq!(merged.subscriptions[3], "https://new.example/@four");
        assert_eq!(
            merged.playlists,
            vec!["{\"id\":\"one\"}", "{\"id\":\"two\"}"]
        );

        let (_, empty) = merge_archive(&merged, &merged);
        assert_eq!(
            empty.total(),
            0,
            "merging an archive into itself is a no-op"
        );
    }

    #[test]
    fn merge_matches_groups_by_id_and_by_name() {
        let target = ExportArchive {
            subscription_groups: vec![
                SubscriptionGroup {
                    id: "g1".into(),
                    name: "One".into(),
                    urls: vec!["https://a.example".into()],
                    ..Default::default()
                },
                SubscriptionGroup {
                    name: "Named".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let source = ExportArchive {
            subscription_groups: vec![
                SubscriptionGroup {
                    id: "g1".into(),
                    name: "Renamed".into(),
                    urls: vec!["https://a.example".into(), "https://b.example".into()],
                    ..Default::default()
                },
                SubscriptionGroup {
                    name: "named".into(),
                    urls: vec!["https://c.example".into()],
                    ..Default::default()
                },
                SubscriptionGroup {
                    id: "g2".into(),
                    name: "Two".into(),
                    urls: vec!["https://d.example".into(), "https://d.example".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let (merged, report) = merge_archive(&target, &source);

        assert_eq!(report.updated_groups, 2);
        assert_eq!(report.new_groups, 1);
        assert_eq!(report.group_urls, 3);
        assert_eq!(merged.subscription_groups.len(), 3);
        assert_eq!(
            merged.subscription_groups[0].urls,
            vec!["https://a.example", "https://b.example"]
        );
        assert_eq!(
            merged.subscription_groups[0].name, "One",
            "an existing group keeps its name"
        );
        assert!(merged.subscription_groups[0].last_change > 0);
        assert_eq!(
            merged.subscription_groups[1].urls,
            vec!["https://c.example"]
        );
        assert_eq!(merged.subscription_groups[2].id, "g2");
    }

    #[test]
    fn merge_prompt_loads_another_archive_and_is_undoable() {
        let dir =
            std::env::temp_dir().join(format!("grayjay-export-tui-{}-merge", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target_path = dir.join("target.zip");
        let source_path = dir.join("source.zip");
        explorer_with_subscriptions()
            .archive
            .save(&target_path)
            .unwrap();
        ExportArchive {
            subscriptions: vec!["https://new.example/@four".into()],
            ..Default::default()
        }
        .save(&source_path)
        .unwrap();

        let mut explorer = explorer_with_subscriptions();
        explorer.path = target_path;
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::MergeInput);
        for c in source_path.to_string_lossy().chars() {
            explorer
                .handle_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::empty()))
                .unwrap();
        }
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()))
            .unwrap();

        assert_eq!(explorer.mode, InputMode::Normal);
        assert_eq!(explorer.archive.subscriptions.len(), 4);
        assert!(explorer.dirty);
        assert!(
            explorer.status.contains("Merged 1 subscriptions"),
            "status: {}",
            explorer.status
        );

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.archive.subscriptions.len(), 3);
        assert!(!explorer.dirty);

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn explorer_with_caches() -> Explorer {
        let mut explorer = explorer_with_subscriptions();
        explorer.archive.subscriptions = vec![
            "https://youtube.com/@one".into(),
            "https://youtube.com/@alt-sub".into(),
        ];
        explorer.archive.subscription_groups = vec![SubscriptionGroup {
            name: "Group".into(),
            urls: vec!["https://group.example/@kept".into()],
            ..Default::default()
        }];
        explorer.archive.history = vec![HistoryEntry {
            url: "https://video.example/watch-keep".into(),
            title: "Keep".into(),
            datetime: now_unix(),
            position: 0,
        }];
        explorer.archive.playlists = vec![
            "My list:::playlist-1\nhttps://video.example/playlist-keep\nhttps://video.example/watch-keep\n"
                .into(),
        ];
        explorer.archive.cache_videos = vec![
            CachedVideo {
                url: Some("https://video.example/watch-keep".into()),
                ..Default::default()
            },
            CachedVideo {
                url: Some("https://video.example/playlist-keep".into()),
                ..Default::default()
            },
            CachedVideo {
                url: Some("https://video.example/orphan".into()),
                ..Default::default()
            },
        ];
        explorer.archive.cache_channels = vec![
            CachedChannel {
                url: Some("https://youtube.com/@one".into()),
                ..Default::default()
            },
            CachedChannel {
                url: Some("https://group.example/@kept".into()),
                ..Default::default()
            },
            CachedChannel {
                url: Some("https://alt.example/chan".into()),
                url_alternatives: vec!["https://youtube.com/@alt-sub".into()],
                ..Default::default()
            },
            CachedChannel {
                url: Some("https://orphan.example/@gone".into()),
                ..Default::default()
            },
        ];
        explorer.reset_list();
        explorer
    }

    #[test]
    fn cache_rebuild_drops_only_orphans_and_is_undoable() {
        let mut explorer = explorer_with_caches();
        assert_eq!(explorer.orphan_cache_counts(), (1, 1));

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('R'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::ConfirmDelete);
        assert!(
            explorer
                .status
                .contains("1 orphan video(s) and 1 orphan channel(s)"),
            "status: {}",
            explorer.status
        );

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::empty()))
            .unwrap();

        assert_eq!(explorer.mode, InputMode::Normal);
        assert_eq!(explorer.archive.cache_videos.len(), 2);
        assert_eq!(explorer.archive.cache_channels.len(), 3);
        assert!(explorer.dirty);
        assert!(
            explorer
                .status
                .contains("dropped 1 video(s) and 1 channel(s)"),
            "status: {}",
            explorer.status
        );

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.archive.cache_videos.len(), 3);
        assert_eq!(explorer.archive.cache_channels.len(), 4);
        assert!(!explorer.dirty);
    }

    #[test]
    fn cache_rebuild_is_a_no_op_for_clean_caches() {
        let mut explorer = explorer_with_caches();
        explorer.apply_cache_rebuild();
        let undo_len = explorer.undo.len();

        explorer.start_cache_rebuild();

        assert_eq!(explorer.mode, InputMode::Normal);
        assert!(
            explorer.status.contains("nothing to drop"),
            "status: {}",
            explorer.status
        );
        assert_eq!(explorer.undo.len(), undo_len);
    }

    #[test]
    fn save_as_writes_a_new_path_and_updates_the_session() {
        let dir =
            std::env::temp_dir().join(format!("grayjay-export-tui-{}-save-as", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let source_path = dir.join("source.zip");
        let target_path = dir.join("target.zip");
        explorer_with_subscriptions()
            .archive
            .save(&source_path)
            .unwrap();

        let mut explorer = explorer_with_subscriptions();
        explorer.path = source_path.clone();
        explorer.push_undo();
        explorer
            .archive
            .subscriptions
            .push("https://new.example/@four".into());
        explorer.dirty = true;

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('S'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::SaveAsInput);
        assert_eq!(explorer.save_as_buffer, source_path.display().to_string());

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL))
            .unwrap();
        assert!(explorer.save_as_buffer.is_empty());
        for c in target_path.to_string_lossy().chars() {
            explorer
                .handle_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::empty()))
                .unwrap();
        }
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()))
            .unwrap();

        assert_eq!(explorer.mode, InputMode::Normal);
        assert_eq!(explorer.path, target_path);
        assert!(!explorer.dirty);
        assert!(explorer.undo.is_empty(), "save discards undo history");
        assert!(source_path.exists(), "the original file is left alone");
        let saved = ExportArchive::load(&target_path).unwrap();
        assert_eq!(saved.subscriptions.len(), 4);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_as_blocks_unparsed_data_until_forced() {
        let dir = std::env::temp_dir().join(format!(
            "grayjay-export-tui-{}-save-as-unparsed",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target_path = dir.join("blocked.zip");

        let mut explorer = explorer_with_subscriptions();
        explorer
            .archive
            .unparsed_entries
            .insert("stores/FutureStore".into(), b"not json".to_vec());
        explorer.save_as_buffer = target_path.display().to_string();

        explorer.apply_save_as(false);
        assert!(!target_path.exists());
        assert!(
            explorer.status.contains("Ctrl-S"),
            "status: {}",
            explorer.status
        );

        explorer.apply_save_as(true);
        assert!(target_path.exists());
        assert_eq!(explorer.path, target_path);
        assert!(!explorer.dirty);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_as_cancels_with_esc() {
        let mut explorer = explorer_with_subscriptions();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('S'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::SaveAsInput);

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()))
            .unwrap();

        assert_eq!(explorer.mode, InputMode::Normal);
        assert!(explorer.save_as_buffer.is_empty());
        assert!(
            explorer.status.contains("cancelled"),
            "status: {}",
            explorer.status
        );
    }

    fn explorer_with_history(ages_in_days: &[i64]) -> Explorer {
        let tab_index = Tab::ALL
            .iter()
            .position(|tab| *tab == Tab::History)
            .unwrap();
        let now = now_unix();
        let mut explorer = Explorer {
            archive: ExportArchive {
                history: ages_in_days
                    .iter()
                    .enumerate()
                    .map(|(index, days)| HistoryEntry {
                        url: format!("https://example.com/{index}"),
                        datetime: now.saturating_sub(days.saturating_mul(86_400)),
                        title: format!("Video {index}"),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
            tab_index,
            ..Default::default()
        };
        explorer.reset_list();
        explorer
    }

    #[test]
    fn prune_keep_newest_asks_then_deletes_and_undoes() {
        let mut explorer = explorer_with_history(&[1, 2, 10]);

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::PruneMenu);

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::empty()))
            .unwrap();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::PruneInput);

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::empty()))
            .unwrap();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()))
            .unwrap();

        assert_eq!(explorer.mode, InputMode::ConfirmDelete);
        assert!(
            explorer.status.contains("Delete 1 history entries"),
            "status: {}",
            explorer.status
        );

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.archive.history.len(), 2);
        assert!(
            explorer
                .archive
                .history
                .iter()
                .all(|entry| entry.title != "Video 2"),
            "the ten-day-old entry should be gone"
        );
        assert!(explorer.dirty);

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.archive.history.len(), 3);
        assert!(!explorer.dirty);
    }

    #[test]
    fn prune_older_than_days_removes_only_old_entries() {
        let mut explorer = explorer_with_history(&[2, 40]);

        assert_eq!(
            explorer.history_prune_count(PruneMode::OlderThanDays, 30),
            1
        );
        explorer.apply_history_prune(PruneMode::OlderThanDays, 30);

        assert_eq!(explorer.archive.history.len(), 1);
        assert_eq!(explorer.archive.history[0].title, "Video 0");
        assert!(explorer.status.contains("Deleted 1"));
    }

    #[test]
    fn prune_rejects_non_positive_numbers() {
        let mut explorer = explorer_with_history(&[1]);
        explorer.open_prune_menu();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()))
            .unwrap();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('0'), KeyModifiers::empty()))
            .unwrap();
        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()))
            .unwrap();

        assert_eq!(explorer.mode, InputMode::PruneInput);
        assert!(explorer.status.contains("positive"));
    }

    #[test]
    fn help_menu_documents_new_controls() {
        let explorer = Explorer::default();
        let help = text_string(&explorer.help_text());
        for expected in ["GLOBAL", "config menu", "cycle color theme", "Ctrl-S"] {
            assert!(help.contains(expected), "missing {expected} in help");
        }
    }

    #[test]
    fn config_menu_navigates_and_changes_theme() {
        let mut explorer = Explorer::default();
        assert_eq!(explorer.config_menu_item(), ConfigMenuItem::Theme);
        explorer.handle_config_menu_key(KeyEvent::new(KeyCode::Right, KeyModifiers::empty()));
        assert_eq!(explorer.theme_name, ThemeName::FOREST);
        explorer.handle_config_menu_key(KeyEvent::new(KeyCode::Down, KeyModifiers::empty()));
        assert_eq!(explorer.config_menu_item(), ConfigMenuItem::ArchiveSettings);
        explorer.handle_config_menu_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()));
        assert_eq!(explorer.mode, InputMode::PropertyList);
    }

    fn rendered_text(explorer: &mut Explorer) -> String {
        let backend = TestBackend::new(100, 40);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| explorer.draw(frame, frame.area()).unwrap())
            .unwrap();
        let buffer = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                out.push_str(buffer[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn base_view_renders_banner_and_themed_title() {
        let mut explorer = Explorer::default();
        let rendered = rendered_text(&mut explorer);
        assert!(rendered.contains("██████"), "banner missing");
        assert!(rendered.contains("Grayjay Export"), "title missing");
        assert!(rendered.contains("Midnight"), "theme label missing");
        assert!(rendered.contains("Overview"), "tabs missing");
    }

    #[test]
    fn help_and_config_overlays_render() {
        let mut explorer = Explorer {
            mode: InputMode::Help,
            ..Default::default()
        };
        let rendered = rendered_text(&mut explorer);
        assert!(rendered.contains("GLOBAL"), "help sections missing");
        assert!(rendered.contains("config menu"), "help controls missing");

        explorer = Explorer {
            mode: InputMode::ConfigMenu,
            ..Default::default()
        };
        let rendered = rendered_text(&mut explorer);
        assert!(rendered.contains("Color theme"), "config options missing");
        assert!(rendered.contains("Options"), "config detail missing");
    }

    #[test]
    fn save_is_blocked_until_unparsed_data_is_acknowledged() {
        let mut explorer = Explorer {
            archive: ExportArchive {
                unparsed_entries: [("settings".to_string(), b"broken".to_vec())].into(),
                ..Default::default()
            },
            ..Default::default()
        };

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::empty()))
            .unwrap();

        assert!(
            explorer.status.contains("unparsed"),
            "status: {}",
            explorer.status
        );
        assert!(
            explorer.status.contains("Ctrl-S"),
            "status: {}",
            explorer.status
        );
    }

    #[test]
    fn ctrl_s_forces_save_with_unparsed_data() {
        let path = std::env::temp_dir().join(format!(
            "grayjay-export-tui-{}-forced-save.zip",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let mut explorer = Explorer {
            archive: ExportArchive {
                unparsed_entries: [("settings".to_string(), b"broken".to_vec())].into(),
                ..Default::default()
            },
            path: path.clone(),
            ..Default::default()
        };

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL))
            .unwrap();

        assert!(path.exists(), "forced save did not write the archive");
        let reloaded = ExportArchive::load(&path).unwrap();
        assert_eq!(
            reloaded.unparsed_entries.get("settings").map(Vec::as_slice),
            Some(b"broken".as_slice())
        );
        assert!(
            explorer.status.contains("preserved verbatim"),
            "status: {}",
            explorer.status
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn quit_is_blocked_while_dirty_and_confirmed_with_y() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut explorer = Explorer {
            dirty: true,
            command_tx: Some(tx),
            ..Default::default()
        };

        assert!(!explorer.can_quit());
        explorer.update(Action::Quit).unwrap();
        assert_eq!(explorer.mode, InputMode::ConfirmDiscard);
        assert_eq!(explorer.pending_discard, Some(DiscardTarget::Quit));

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::empty()))
            .unwrap();

        let mut actions = Vec::new();
        while let Ok(action) = rx.try_recv() {
            actions.push(action);
        }
        assert!(actions.contains(&Action::ForceQuit), "actions: {actions:?}");
        assert!(explorer.pending_discard.is_none());
    }

    #[test]
    fn reload_asks_before_discarding_unsaved_changes() {
        let mut explorer = Explorer {
            dirty: true,
            ..Default::default()
        };

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::ConfirmDiscard);
        assert_eq!(explorer.pending_discard, Some(DiscardTarget::Reload));

        explorer
            .handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()))
            .unwrap();
        assert_eq!(explorer.mode, InputMode::Normal);
        assert!(explorer.pending_discard.is_none());
        assert!(explorer.dirty, "cancelling must keep the unsaved state");
    }

    #[test]
    fn clean_explorer_can_quit_without_confirmation() {
        assert!(Explorer::default().can_quit());
    }

    #[test]
    fn settings_editing_uses_shared_property_editor() {
        let mut explorer = Explorer::default();
        explorer.open_property_editor_at(PropTarget::GlobalSettings, 0);
        assert_eq!(explorer.mode, InputMode::PropertyList);
        assert!(explorer.archive.settings.is_some());

        explorer.start_prop_add();
        assert_eq!(explorer.mode, InputMode::Editing);
        if let Some(edit) = &mut explorer.edit {
            edit.buffer = "theme".to_string();
        }
        explorer.try_commit();
        assert_eq!(explorer.mode, InputMode::Editing);
        if let Some(edit) = &mut explorer.edit {
            edit.buffer = "true".to_string();
        }
        explorer.try_commit();

        assert_eq!(explorer.mode, InputMode::PropertyList);
        assert!(
            explorer
                .archive
                .settings
                .as_ref()
                .is_some_and(|s| s.to_property_map().contains_key("theme"))
        );
        assert!(explorer.dirty);
    }
}
