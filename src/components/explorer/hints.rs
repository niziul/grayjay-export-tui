use super::helpers::*;
use super::*;

impl Explorer {
    /// Contextual footer for the current tab and modal, fitted to `width`.
    ///
    /// Each candidate is tried in order from most to least detailed and the
    /// first one that fits is used. Very narrow terminals get the shortest
    /// hint truncated rather than pushing the main content out of the layout.
    pub(super) fn footer_hints(&self, width: u16) -> String {
        let width = width as usize;
        match self.mode {
            InputMode::Normal => self.normal_hints(width),
            InputMode::Editing => {
                let multiline = self.edit.as_ref().is_some_and(|edit| {
                    matches!(
                        edit.kind,
                        EditKind::Playlist | EditKind::VideoJson | EditKind::ChannelJson
                    )
                });
                let hint = if multiline {
                    " type · Enter newline · Tab indent · Ctrl-S save · Esc cancel "
                } else {
                    " type · Enter next/save · Esc cancel "
                };
                truncate(hint, width)
            }
            InputMode::ConfirmDelete => truncate(" y confirm · n/Esc cancel ", width),
            InputMode::ConfirmDiscard => truncate(" y confirm · n/Esc cancel ", width),
            InputMode::ConfirmExternalChange => truncate(
                " y overwrite · r reload from disk · n/Esc keep editing ",
                width,
            ),
            InputMode::PropertyList => truncate(
                " ↑/↓ select · j/k detail · a add · e/Enter edit · x delete · Ctrl-S save · Esc close ",
                width,
            ),
            InputMode::GroupEditor => truncate(
                " j/k select · ↑/↓ detail · a add URL · e/Enter edit · x delete · s save · Esc close ",
                width,
            ),
            InputMode::Filter => {
                truncate(" type · Backspace delete · Enter apply · Esc clear ", width)
            }
            InputMode::PruneMenu => {
                truncate(" ↑/↓ or j/k select · Enter choose · Esc cancel ", width)
            }
            InputMode::PruneInput => {
                truncate(" digits · Backspace delete · Enter next · Esc back ", width)
            }
            InputMode::MergeInput => truncate(" type path · Enter merge · Esc cancel ", width),
            InputMode::SaveAsInput => truncate(
                " type path · Enter save · Ctrl-S force · Ctrl-U clear · Esc cancel ",
                width,
            ),
            InputMode::Help => truncate(" ↑/↓ or j/k scroll · Esc/Enter/q close ", width),
            InputMode::ConfigMenu => truncate(
                " ↑/↓ select · Enter open · t cycle theme · ←/→ theme · Esc/q close ",
                width,
            ),
            InputMode::CommandPalette => truncate(
                " type to search · ↑/↓ select · Enter run · Esc cancel ",
                width,
            ),
        }
    }

    /// Message shown when the current collection has no visible rows.
    ///
    /// Returns `None` for Overview (which always renders its summary) and
    /// while rows are visible. A filtered-to-zero list is distinguished from a
    /// genuinely empty collection so the suggested next action is correct.
    pub(super) fn empty_state_text(&self) -> Option<String> {
        let tab = self.current_tab();
        if tab == Tab::Overview || self.list_len() > 0 {
            return None;
        }
        if self.total_len() > 0 {
            return Some(format!(
                "No {} match \"{}\".\nPress / to edit the filter, then Esc to clear it.",
                tab.title().to_lowercase(),
                truncate(self.filter(), 30)
            ));
        }
        Some(
            match tab {
                Tab::Overview => return None,
                Tab::Settings => {
                    "No settings properties in this archive.\nPress a to add one."
                }
                Tab::Subscriptions => {
                    "No subscriptions in this archive.\nPress a to add one, or m to merge another export."
                }
                Tab::Groups => "No subscription groups in this archive.\nPress a to create one.",
                Tab::History => {
                    "No history entries in this archive.\nPress a to add one, or m to merge another export."
                }
                Tab::Playlists => {
                    "No playlists in this archive.\nPress a to add one, or m to merge another export."
                }
                Tab::Plugins => "No plugins configured in this archive.\nPress a to add one.",
                Tab::Videos => {
                    "No cached videos in this archive.\nPress a to add one, or R to rebuild caches."
                }
                Tab::Channels => {
                    "No cached channels in this archive.\nPress a to add one, or R to rebuild caches."
                }
            }
            .to_string(),
        )
    }

    fn normal_hints(&self, width: usize) -> String {
        let tab = self.current_tab();
        let nav = match tab {
            Tab::Overview => "←/→ sections · ↑/↓ scroll",
            _ => "←/→ sections · j/k select · ↑/↓ detail",
        };
        let filter_sort = match tab {
            Tab::Overview => "",
            _ => " · / filter · o sort",
        };
        let actions = match tab {
            Tab::Overview => "",
            Tab::Settings => " · a add · e/Enter edit · x delete",
            Tab::Subscriptions => " · a add · e/Enter edit · x delete · d dedupe",
            Tab::Groups => " · a new group · e/Enter open · x delete · d dedupe",
            Tab::History => " · a add · e/Enter edit · x delete · d dedupe · p prune",
            Tab::Playlists => " · a add · e/Enter edit · x delete",
            Tab::Plugins => " · a add · e/Enter edit · p settings · x delete",
            Tab::Videos | Tab::Channels => " · a add · e/Enter edit · x delete",
        };
        let general = "u undo · m merge · R caches";
        let full = format!(
            " {nav}{filter_sort}{actions} · {general} · s save · S save as · r reload · c config · t theme · :/Ctrl-P palette · ? help · q quit "
        );
        let medium =
            format!(" {nav}{filter_sort}{actions} · s save · :/Ctrl-P palette · ? help · q quit ");
        let compact = match tab {
            Tab::Overview => String::new(),
            _ => format!(" {actions} · s save · :/Ctrl-P palette · ? help · q quit "),
        };
        let minimal = match tab {
            Tab::Overview => " ←/→ sections · ↑/↓ scroll · s save · ? help · q quit ".to_string(),
            _ => " j/k select · / filter · s save · ? help · q quit ".to_string(),
        };
        let tiny = " ? help · s save · q quit ";
        [full, medium, compact, minimal, tiny.to_string()]
            .into_iter()
            .filter(|hint| !hint.is_empty())
            .find(|hint| hint.chars().count() <= width)
            .map(|hint| hint.trim_start().to_string())
            .unwrap_or_else(|| truncate(tiny, width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn explorer_on(tab: Tab, archive: ExportArchive) -> Explorer {
        let tab_index = Tab::ALL
            .iter()
            .position(|candidate| *candidate == tab)
            .unwrap();
        let mut explorer = Explorer {
            archive,
            tab_index,
            ..Default::default()
        };
        explorer.reset_list();
        explorer
    }

    #[test]
    fn empty_state_names_the_section_and_next_action() {
        let cases = [
            (Tab::Settings, "settings properties", "Press a"),
            (Tab::Subscriptions, "No subscriptions", "merge"),
            (Tab::Groups, "subscription groups", "create"),
            (Tab::History, "No history", "merge"),
            (Tab::Playlists, "No playlists", "merge"),
            (Tab::Plugins, "No plugins", "Press a"),
            (Tab::Videos, "No cached videos", "rebuild"),
            (Tab::Channels, "No cached channels", "rebuild"),
        ];
        for (tab, expected, action) in cases {
            let explorer = explorer_on(tab, ExportArchive::default());
            let text = explorer
                .empty_state_text()
                .unwrap_or_else(|| panic!("{tab:?} should explain its empty list"));
            assert!(text.contains(expected), "{tab:?}: {text}");
            assert!(text.contains(action), "{tab:?}: {text}");
        }
    }

    #[test]
    fn empty_state_distinguishes_filtered_from_genuinely_empty() {
        let archive = ExportArchive {
            subscriptions: vec!["https://example.com/@one".into()],
            ..Default::default()
        };
        let mut explorer = explorer_on(Tab::Subscriptions, archive);
        explorer.filters[explorer.tab_index] = "zzz".into();
        explorer.reset_list();
        let filtered = explorer.empty_state_text().unwrap();
        assert!(filtered.contains("match \"zzz\""));
        assert!(filtered.contains("Esc"));

        explorer.filters[explorer.tab_index].clear();
        explorer.reset_list();
        assert_eq!(explorer.empty_state_text(), None);

        explorer.archive.subscriptions.clear();
        explorer.reset_list();
        let empty = explorer.empty_state_text().unwrap();
        assert!(empty.contains("No subscriptions"));
        assert!(!empty.contains("match"));
    }

    #[test]
    fn overview_never_shows_an_empty_state() {
        let explorer = explorer_on(Tab::Overview, ExportArchive::default());
        assert_eq!(explorer.empty_state_text(), None);
    }

    #[test]
    fn footer_hints_follow_the_tab() {
        let explorer = explorer_on(Tab::Overview, ExportArchive::default());
        let overview = explorer.footer_hints(300);
        assert!(overview.contains("↑/↓ scroll"));
        assert!(!overview.contains("/ filter"));

        for (tab, expected) in [
            (Tab::Settings, "a add"),
            (Tab::Subscriptions, "d dedupe"),
            (Tab::Groups, "a new group"),
            (Tab::History, "p prune"),
            (Tab::Playlists, "e/Enter edit"),
            (Tab::Plugins, "p settings"),
            (Tab::Videos, "x delete"),
            (Tab::Channels, "x delete"),
        ] {
            let explorer = explorer_on(tab, ExportArchive::default());
            let hints = explorer.footer_hints(300);
            assert!(hints.contains(expected), "{tab:?}: {hints}");
            assert!(hints.contains("? help"), "{tab:?}: {hints}");
            assert!(hints.contains("q quit"), "{tab:?}: {hints}");
        }

        let explorer = explorer_on(Tab::Settings, ExportArchive::default());
        assert!(!explorer.footer_hints(300).contains("d dedupe"));
    }

    #[test]
    fn footer_hints_follow_the_mode() {
        let mut explorer = explorer_on(Tab::Subscriptions, ExportArchive::default());
        explorer.mode = InputMode::Filter;
        assert!(explorer.footer_hints(300).contains("Esc clear"));
        explorer.mode = InputMode::ConfirmDelete;
        assert!(explorer.footer_hints(300).contains("y confirm"));
        explorer.mode = InputMode::Help;
        assert!(explorer.footer_hints(300).contains("scroll"));
    }

    #[test]
    fn footer_hints_fit_narrow_terminals() {
        let explorer = explorer_on(Tab::Subscriptions, ExportArchive::default());
        for width in [20u16, 40, 60, 100] {
            let hints = explorer.footer_hints(width);
            assert!(hints.chars().count() <= width as usize, "{width}: {hints}");
        }
        let narrow = explorer.footer_hints(20);
        assert!(narrow.contains("? help"));

        let explorer = explorer_on(Tab::History, ExportArchive::default());
        assert!(explorer.footer_hints(120).contains("p prune"));
        let explorer = explorer_on(Tab::Subscriptions, ExportArchive::default());
        assert!(explorer.footer_hints(100).contains("d dedupe"));
    }

    #[test]
    fn multiline_editors_mention_ctrl_s_instead_of_enter_save() {
        let mut explorer = explorer_on(Tab::Playlists, ExportArchive::default());
        explorer.edit = Some(EditState {
            kind: EditKind::Playlist,
            buffer: String::new(),
            is_new: true,
            temp: vec![],
            index: None,
            aux: None,
            prompt: String::new(),
        });
        explorer.mode = InputMode::Editing;
        let hints = explorer.footer_hints(300);
        assert!(hints.contains("Ctrl-S save"));
        assert!(hints.contains("Enter newline"));

        explorer.edit = Some(EditState {
            kind: EditKind::Subscription,
            buffer: String::new(),
            is_new: true,
            temp: vec![],
            index: None,
            aux: None,
            prompt: String::new(),
        });
        let hints = explorer.footer_hints(300);
        assert!(hints.contains("Enter next/save"));
    }
}
