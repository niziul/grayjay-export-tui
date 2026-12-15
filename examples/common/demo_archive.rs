use std::collections::{BTreeMap, HashMap};

use grayjay_export_tui::model::{
    CachedChannel, CachedVideo, ExportArchive, ExportInfo, HistoryEntry, PlatformId, Settings,
    SubscriptionGroup, TabSetting, ThumbnailSource, Thumbnails, VideoAuthor,
};
use serde_json::json;

/// A small, fully synthetic export that fills every tab without shipping any
/// real archive data.
pub fn demo_archive() -> ExportArchive {
    let mut plugin_settings = BTreeMap::new();
    plugin_settings.insert(
        "youtube".to_string(),
        BTreeMap::from([
            ("apiKey".to_string(), Some("demo-key".to_string())),
            ("region".to_string(), None),
        ]),
    );
    plugin_settings.insert(
        "invidious".to_string(),
        BTreeMap::from([(
            "instance".to_string(),
            Some("https://inv.example".to_string()),
        )]),
    );

    let mut settings_extra = HashMap::new();
    settings_extra.insert("theme".to_string(), json!("midnight"));

    let subscriptions = vec![
        "https://youtube.com/@channelone".to_string(),
        "https://youtube.com/@channeltwo".to_string(),
        "https://youtube.com/@designnotes".to_string(),
        "https://podcasts.example/feed".to_string(),
        "https://videos.example/@fieldnotes".to_string(),
    ];

    let history = vec![
        HistoryEntry {
            url: "https://youtube.com/watch?v=one".into(),
            datetime: 1_764_300_000,
            position: 42,
            title: "Building a terminal UI".into(),
        },
        HistoryEntry {
            url: "https://youtube.com/watch?v=two".into(),
            datetime: 1_764_200_000,
            position: 1_205,
            title: "Rust patterns for state machines".into(),
        },
        HistoryEntry {
            url: "https://videos.example/watch/three".into(),
            datetime: 1_764_100_000,
            position: 318,
            title: "Designing a color palette".into(),
        },
        HistoryEntry {
            url: "https://podcasts.example/episode/four".into(),
            datetime: 1_764_000_000,
            position: 2_410,
            title: "Clean archive exports".into(),
        },
    ];

    let video = |name: &str, url: &str, channel: &str| CachedVideo {
        id: None,
        name: Some(name.to_string()),
        thumbnails: Thumbnails {
            sources: vec![ThumbnailSource {
                url: "https://img.example/thumb.jpg".into(),
                quality: 1,
            }],
        },
        author: Some(VideoAuthor {
            id: None,
            name: Some(channel.to_string()),
            url: Some(format!("https://youtube.com/@{channel}")),
            thumbnail: None,
            subscribers: Some(12_400),
        }),
        datetime: 1_764_300_000,
        url: Some(url.to_string()),
        share_url: Some(format!(
            "https://youtu.be/{}",
            url.rsplit('=').next().unwrap_or("x")
        )),
        duration: Some(842),
        view_count: Some(51_200),
        extra: HashMap::new(),
    };

    let channel = |name: &str, url: &str, subscribers: i64| CachedChannel {
        id: Some(PlatformId {
            platform: "youtube".into(),
            value: name.to_lowercase().replace(' ', "-"),
            plugin_id: "youtube".into(),
            claim_type: None,
        }),
        name: Some(name.to_string()),
        thumbnail: Some("https://img.example/avatar.jpg".into()),
        banner: None,
        subscribers: Some(subscribers),
        description: Some("Notes, tutorials, and experiments.".into()),
        url: Some(url.to_string()),
        links: json!([]),
        url_alternatives: vec![url.replace("youtube.com", "inv.example")],
        extra: HashMap::new(),
    };

    ExportArchive {
        export_info: Some(ExportInfo {
            version: "1".into(),
        }),
        settings: Some(Settings {
            did_first_start: Some(true),
            advanced_settings: Some(false),
            tabs: Some(vec![
                TabSetting {
                    id: 1,
                    enabled: true,
                },
                TabSetting {
                    id: 2,
                    enabled: true,
                },
            ]),
            extra: settings_extra,
        }),
        subscriptions,
        playlists: vec![
            json!({"name": "Watch Later", "urls": ["https://youtube.com/watch?v=one"]}).to_string(),
            json!({"name": "Favourites", "urls": ["https://youtube.com/watch?v=two"]}).to_string(),
            json!({"name": "Design refs", "urls": ["https://videos.example/watch/three"]})
                .to_string(),
        ],
        watch_later: vec![json!({
            "name": "Later one",
            "url": "https://youtube.com/watch?v=later",
            "datetime": 1_764_400_000,
        })],
        subscription_groups: vec![
            SubscriptionGroup {
                id: "favourites".into(),
                name: "Favourites".into(),
                image: None,
                urls: vec![
                    "https://youtube.com/@channelone".into(),
                    "https://youtube.com/@designnotes".into(),
                ],
                last_change: 1_764_300_000,
                creation_time: 1_700_000_000,
            },
            SubscriptionGroup {
                id: "podcasts".into(),
                name: "Podcasts".into(),
                image: None,
                urls: vec!["https://podcasts.example/feed".into()],
                last_change: 1_764_000_000,
                creation_time: 1_700_100_000,
            },
        ],
        history,
        plugins: BTreeMap::from([
            (
                "youtube".to_string(),
                "https://plugins.example/youtube.js".to_string(),
            ),
            (
                "invidious".to_string(),
                "https://plugins.example/invidious.js".to_string(),
            ),
        ]),
        plugin_settings,
        cache_videos: vec![
            video(
                "Building a terminal UI",
                "https://youtube.com/watch?v=one",
                "channelone",
            ),
            video(
                "Rust patterns for state machines",
                "https://youtube.com/watch?v=two",
                "channeltwo",
            ),
        ],
        cache_channels: vec![
            channel("Channel One", "https://youtube.com/@channelone", 12_400),
            channel("Design Notes", "https://youtube.com/@designnotes", 3_800),
        ],
        ..ExportArchive::default()
    }
}
