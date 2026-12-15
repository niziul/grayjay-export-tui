use ratatui::{Terminal, backend::TestBackend};

use super::helpers::*;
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
    let dir = std::env::temp_dir().join(format!("grayjay-export-tui-{}-merge", std::process::id()));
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
    rendered_text_at(explorer, 100, 40)
}

fn rendered_text_at(explorer: &mut Explorer, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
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

fn render_welcome(width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    let theme = Theme::new(ThemeName::MIDNIGHT);
    terminal
        .draw(|frame| {
            crate::splash::render(
                frame,
                crate::splash::welcome_panel(frame.area()),
                &mut None,
                theme,
            );
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn startup_welcome_renders_a_centered_menu() {
    let rendered = render_welcome(120, 30);
    let expected_title = format!("Grayjay Export v{} · welcome", env!("CARGO_PKG_VERSION"));
    assert!(rendered.contains(&expected_title), "{rendered}");
    assert!(
        rendered.contains("No export_*.zip found in the current directory."),
        "{rendered}"
    );
    assert!(rendered.contains("[o]"), "{rendered}");
    assert!(rendered.contains("Open Export"), "{rendered}");
    assert!(rendered.contains("[q]"), "{rendered}");
    assert!(rendered.contains("Quit"), "{rendered}");
    let top = rendered.lines().nth(7).unwrap();
    assert!(
        top.starts_with(&" ".repeat(28)) && top.contains("┌"),
        "panel is not centered: {top:?}"
    );
}

#[test]
fn startup_welcome_stays_usable_in_a_narrow_terminal() {
    let rendered = render_welcome(40, 12);
    assert!(rendered.contains("Open Export"), "{rendered}");
    assert!(rendered.contains("Quit"), "{rendered}");
}

#[test]
fn empty_sections_render_an_actionable_explanation() {
    for (tab, expected) in [
        (Tab::Settings, "No settings properties"),
        (Tab::Subscriptions, "No subscriptions"),
        (Tab::Groups, "No subscription groups"),
        (Tab::History, "No history entries"),
        (Tab::Playlists, "No playlists"),
        (Tab::Plugins, "No plugins configured"),
        (Tab::Videos, "No cached videos"),
        (Tab::Channels, "No cached channels"),
    ] {
        let mut explorer = Explorer {
            tab_index: Tab::ALL
                .iter()
                .position(|candidate| *candidate == tab)
                .unwrap(),
            ..Default::default()
        };
        explorer.reset_list();
        let rendered = rendered_text_at(&mut explorer, 220, 40);
        assert!(rendered.contains(expected), "{tab:?}: {rendered}");
        assert!(rendered.contains("Press a"), "{tab:?}: {rendered}");
    }
}

#[test]
fn filtered_to_zero_renders_a_filter_specific_empty_state() {
    let mut explorer = explorer_with_subscriptions();
    explorer.filters[explorer.tab_index] = "zzz".into();
    explorer.reset_list();
    let rendered = rendered_text_at(&mut explorer, 220, 40);
    assert!(rendered.contains("No subscriptions match"), "{rendered}");
    assert!(rendered.contains("Esc to clear"), "{rendered}");
    assert!(!rendered.contains("Press a to add one"), "{rendered}");
}

#[test]
fn footer_shows_contextual_hints_per_section() {
    for (tab, expected) in [
        (Tab::Overview, "↑/↓ scroll"),
        (Tab::Settings, "a add"),
        (Tab::Subscriptions, "d dedupe"),
        (Tab::Groups, "a new group"),
        (Tab::History, "p prune"),
        (Tab::Playlists, "e/Enter edit"),
        (Tab::Plugins, "p settings"),
        (Tab::Videos, "x delete"),
        (Tab::Channels, "x delete"),
    ] {
        let mut explorer = Explorer {
            tab_index: Tab::ALL
                .iter()
                .position(|candidate| *candidate == tab)
                .unwrap(),
            ..Default::default()
        };
        explorer.reset_list();
        let rendered = rendered_text_at(&mut explorer, 300, 40);
        assert!(rendered.contains(expected), "{tab:?}: {rendered}");
    }
}

#[test]
fn narrow_terminal_keeps_footer_and_empty_state_readable() {
    let mut explorer = Explorer {
        tab_index: Tab::ALL
            .iter()
            .position(|tab| *tab == Tab::Settings)
            .unwrap(),
        ..Default::default()
    };
    explorer.reset_list();
    let rendered = rendered_text_at(&mut explorer, 40, 20);
    assert!(rendered.contains("No settings"), "{rendered}");
    assert!(rendered.contains("? help"), "{rendered}");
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

fn scratch_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("grayjay-export-tui-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Load a real archive from disk so the explorer records the file identity.
fn explorer_loaded_from(path: &PathBuf) -> Explorer {
    Explorer::new(ExportArchive::load(path).unwrap(), path.clone())
}

fn press(explorer: &mut Explorer, code: KeyCode) {
    explorer
        .handle_key_event(KeyEvent::new(code, KeyModifiers::empty()))
        .unwrap();
}

/// Rewrite `path` with different, valid archive content to simulate another
/// program saving over it.
fn replace_on_disk(path: &PathBuf, archive: &ExportArchive) {
    let staged = path.with_extension("external");
    archive.save(&staged).unwrap();
    std::fs::rename(&staged, path).unwrap();
}

#[test]
fn save_writes_and_records_the_new_file_identity() {
    let dir = scratch_dir("save-clean");
    let path = dir.join("export.zip");
    ExportArchive::default().save(&path).unwrap();
    let mut explorer = explorer_loaded_from(&path);
    explorer.dirty = true;
    explorer
        .archive
        .subscriptions
        .push("https://youtube.com/@new".into());

    press(&mut explorer, KeyCode::Char('s'));

    assert_eq!(explorer.mode, InputMode::Normal);
    assert!(!explorer.dirty);
    assert!(explorer.status.contains("Saved to"), "{}", explorer.status);
    assert_eq!(
        ExportArchive::load(&path).unwrap().subscriptions,
        vec!["https://youtube.com/@new"]
    );
    // Saving twice in a row must not prompt: the stored identity is refreshed.
    explorer.dirty = true;
    press(&mut explorer, KeyCode::Char('s'));
    assert_eq!(explorer.mode, InputMode::Normal);
}

#[test]
fn save_prompts_instead_of_overwriting_an_externally_changed_archive() {
    let dir = scratch_dir("external-save");
    let path = dir.join("export.zip");
    ExportArchive::default().save(&path).unwrap();
    let mut explorer = explorer_loaded_from(&path);
    explorer.dirty = true;
    explorer
        .archive
        .subscriptions
        .push("https://youtube.com/@mine".into());

    replace_on_disk(
        &path,
        &ExportArchive {
            subscriptions: vec!["https://youtube.com/@theirs".into()],
            ..Default::default()
        },
    );
    let external = std::fs::read(&path).unwrap();

    press(&mut explorer, KeyCode::Char('s'));

    assert_eq!(explorer.mode, InputMode::ConfirmExternalChange);
    let pending = explorer.pending_external.as_ref().unwrap();
    assert_eq!(pending.path, path);
    assert!(!pending.save_as);
    assert_eq!(std::fs::read(&path).unwrap(), external);
    assert!(explorer.dirty, "in-memory edits must survive");
    assert_eq!(
        explorer.archive.subscriptions,
        vec!["https://youtube.com/@mine"]
    );
    assert!(
        explorer.status.contains("changed on disk"),
        "{}",
        explorer.status
    );
}

#[test]
fn external_change_prompt_can_reload_from_disk() {
    let dir = scratch_dir("external-reload");
    let path = dir.join("export.zip");
    ExportArchive::default().save(&path).unwrap();
    let mut explorer = explorer_loaded_from(&path);
    explorer.dirty = true;
    explorer
        .archive
        .subscriptions
        .push("https://youtube.com/@mine".into());
    replace_on_disk(
        &path,
        &ExportArchive {
            subscriptions: vec!["https://youtube.com/@theirs".into()],
            ..Default::default()
        },
    );
    press(&mut explorer, KeyCode::Char('s'));
    assert_eq!(explorer.mode, InputMode::ConfirmExternalChange);

    press(&mut explorer, KeyCode::Char('r'));

    assert_eq!(explorer.mode, InputMode::Normal);
    assert!(!explorer.dirty);
    assert!(explorer.pending_external.is_none());
    assert_eq!(
        explorer.archive.subscriptions,
        vec!["https://youtube.com/@theirs"]
    );
}

#[test]
fn external_change_prompt_can_keep_editing_without_touching_the_file() {
    let dir = scratch_dir("external-cancel");
    let path = dir.join("export.zip");
    ExportArchive::default().save(&path).unwrap();
    let mut explorer = explorer_loaded_from(&path);
    explorer.dirty = true;
    explorer
        .archive
        .subscriptions
        .push("https://youtube.com/@mine".into());
    replace_on_disk(
        &path,
        &ExportArchive {
            subscriptions: vec!["https://youtube.com/@theirs".into()],
            ..Default::default()
        },
    );
    let external = std::fs::read(&path).unwrap();
    press(&mut explorer, KeyCode::Char('s'));

    press(&mut explorer, KeyCode::Esc);

    assert_eq!(explorer.mode, InputMode::Normal);
    assert!(explorer.dirty);
    assert!(explorer.pending_external.is_none());
    assert_eq!(std::fs::read(&path).unwrap(), external);
    assert_eq!(
        explorer.archive.subscriptions,
        vec!["https://youtube.com/@mine"]
    );
}

#[test]
fn confirming_overwrite_saves_and_backs_up_the_external_file() {
    let dir = scratch_dir("external-overwrite");
    let path = dir.join("export.zip");
    ExportArchive::default().save(&path).unwrap();
    let mut explorer = explorer_loaded_from(&path);
    explorer.dirty = true;
    explorer
        .archive
        .subscriptions
        .push("https://youtube.com/@mine".into());
    replace_on_disk(
        &path,
        &ExportArchive {
            subscriptions: vec!["https://youtube.com/@theirs".into()],
            ..Default::default()
        },
    );
    press(&mut explorer, KeyCode::Char('s'));

    press(&mut explorer, KeyCode::Char('y'));

    assert_eq!(explorer.mode, InputMode::Normal);
    assert!(!explorer.dirty);
    assert!(explorer.pending_external.is_none());
    assert_eq!(
        ExportArchive::load(&path).unwrap().subscriptions,
        vec!["https://youtube.com/@mine"]
    );
    assert_eq!(
        ExportArchive::load(dir.join("export.zip.bak"))
            .unwrap()
            .subscriptions,
        vec!["https://youtube.com/@theirs"],
        "the replaced file is kept as the backup"
    );
}

#[test]
fn save_as_to_the_same_path_is_guarded_but_a_new_path_is_not() {
    let dir = scratch_dir("external-save-as");
    let path = dir.join("export.zip");
    ExportArchive::default().save(&path).unwrap();
    let mut explorer = explorer_loaded_from(&path);
    explorer.dirty = true;
    replace_on_disk(
        &path,
        &ExportArchive {
            subscriptions: vec!["https://youtube.com/@theirs".into()],
            ..Default::default()
        },
    );

    explorer.mode = InputMode::SaveAsInput;
    explorer.save_as_buffer = path.display().to_string();
    explorer.apply_save_as(false);
    assert_eq!(explorer.mode, InputMode::ConfirmExternalChange);
    assert_eq!(
        ExportArchive::load(&path).unwrap().subscriptions,
        vec!["https://youtube.com/@theirs"],
        "same-path save must not overwrite"
    );

    let other = dir.join("copy.zip");
    explorer.mode = InputMode::SaveAsInput;
    explorer.save_as_buffer = other.display().to_string();
    explorer.apply_save_as(false);

    assert_eq!(explorer.mode, InputMode::Normal);
    assert_eq!(explorer.path, other);
    assert!(other.exists());
    assert_eq!(
        ExportArchive::load(&path).unwrap().subscriptions,
        vec!["https://youtube.com/@theirs"],
        "the original keeps the external content"
    );
}
