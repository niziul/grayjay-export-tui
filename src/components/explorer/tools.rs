use super::helpers::*;
use super::*;

impl Explorer {
    pub(super) fn undo(&mut self) {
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

    pub(super) fn cycle_sort(&mut self) {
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
    pub(super) fn duplicate_url_count(&self) -> usize {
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

    pub(super) fn dedupe_urls(&mut self) -> usize {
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

    pub(super) fn start_dedupe(&mut self) {
        let duplicates = self.duplicate_url_count();
        if duplicates == 0 {
            self.set_status("No duplicate URLs on this tab.");
            return;
        }
        self.pending_delete = Some(DeleteTarget::Duplicates);
        self.set_mode(InputMode::ConfirmDelete);
        self.set_status(format!("Remove {duplicates} duplicate URL(s)? (y/n)"));
    }

    pub(super) fn apply_dedupe(&mut self) {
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

    pub(super) fn open_prune_menu(&mut self) {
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

    pub(super) fn handle_prune_menu_key(&mut self, key: KeyEvent) {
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

    pub(super) fn start_prune_input(&mut self) {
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

    pub(super) fn handle_prune_input_key(&mut self, key: KeyEvent) {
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

    pub(super) fn start_prune_confirm(&mut self) {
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
    pub(super) fn history_prune_cutoff(&self, mode: PruneMode, value: usize) -> Option<i64> {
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

    pub(super) fn history_prune_count(&self, mode: PruneMode, value: usize) -> usize {
        let Some(cutoff) = self.history_prune_cutoff(mode, value) else {
            return 0;
        };
        self.archive
            .history
            .iter()
            .filter(|entry| entry.datetime < cutoff)
            .count()
    }

    pub(super) fn apply_history_prune(&mut self, mode: PruneMode, value: usize) {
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

    pub(super) fn open_merge_prompt(&mut self) {
        self.merge_buffer.clear();
        self.set_mode(InputMode::MergeInput);
        self.set_status(
            "Merge from another export: type a .zip/.ezip path, Enter merge, Esc cancel.",
        );
    }

    pub(super) fn handle_merge_key(&mut self, key: KeyEvent) {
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

    pub(super) fn apply_merge(&mut self) {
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
    pub(super) fn referenced_video_urls(&self) -> HashSet<String> {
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
    pub(super) fn referenced_channel_urls(&self) -> HashSet<String> {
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
    pub(super) fn orphan_cache_counts(&self) -> (usize, usize) {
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

    pub(super) fn start_cache_rebuild(&mut self) {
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

    pub(super) fn apply_cache_rebuild(&mut self) {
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

    pub(super) fn handle_filter_key(&mut self, key: KeyEvent) {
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
}
