//! Generates the SVG screenshots embedded in the README.
//!
//! Usage:
//!     cargo run --example screenshots
//!
//! Renders each tab through ratatui's `TestBackend`, then walks the resulting
//! buffer and emits an SVG: one `<rect>` per horizontal background run and one
//! `<text>` per non-blank cell. The archive is synthetic, so no personal export
//! data is committed.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

use color_eyre::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use grayjay_export_tui::{
    components::{Component, explorer::Explorer},
    config::Config,
    model::{
        CachedChannel, CachedVideo, ExportArchive, ExportInfo, HistoryEntry, PlatformId, Settings,
        SubscriptionGroup, TabSetting, ThumbnailSource, Thumbnails, VideoAuthor,
    },
};
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Buffer,
    style::{Color, Modifier},
};
use serde_json::json;

const COLS: u16 = 120;
const ROWS: u16 = 30;
const CW: f32 = 8.0;
const CH: f32 = 16.0;

const TABS: &[&str] = &[
    "overview",
    "settings",
    "subscriptions",
    "groups",
    "history",
    "playlists",
    "plugins",
    "videos",
    "channels",
];

const BG_RESET: &str = "#000000";
const FG_RESET: &str = "#d4d4d4";

fn main() -> Result<()> {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/screenshots");
    fs::create_dir_all(&out)?;

    for (index, slug) in TABS.iter().enumerate() {
        let mut explorer =
            Explorer::new(demo_archive(), PathBuf::from("docs/screenshots/export.zip"));
        explorer.register_config_handler(Config::default())?;
        for _ in 0..index {
            explorer.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::empty()))?;
        }
        save(&mut explorer, &out.join(format!("{slug}.svg")))?;
    }

    println!("wrote screenshots to {}", out.display());
    Ok(())
}

/// A small, fully synthetic export that fills every tab without shipping any
/// real archive data.
fn demo_archive() -> ExportArchive {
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

fn save(explorer: &mut Explorer, path: &Path) -> Result<()> {
    let backend = TestBackend::new(COLS, ROWS);
    let mut terminal = Terminal::new(backend)?;
    terminal.draw(|frame| explorer.draw(frame, frame.area()).expect("draw explorer"))?;
    let svg = render_svg(terminal.backend().buffer());
    fs::write(path, svg)?;
    Ok(())
}

fn render_svg(buf: &Buffer) -> String {
    let cols = buf.area.width as usize;
    let rows = buf.area.height as usize;
    let total_w = cols as f32 * CW;
    let total_h = rows as f32 * CH;

    let mut out = String::new();
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" \
         viewBox=\"0 0 {tw:.0} {th:.0}\" \
         width=\"{tw:.0}\" height=\"{th:.0}\" \
         font-family=\"ui-monospace, SFMono-Regular, Menlo, Consolas, monospace\" \
         font-size=\"13\">\n",
        tw = total_w,
        th = total_h,
    ));

    for y in 0..rows {
        let mut x = 0;
        while x < cols {
            let color = bg_hex(buf[(x as u16, y as u16)].bg);
            let start = x;
            x += 1;
            while x < cols && bg_hex(buf[(x as u16, y as u16)].bg) == color {
                x += 1;
            }
            out.push_str(&format!(
                "<rect x=\"{rx:.1}\" y=\"{ry:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" fill=\"{c}\"/>\n",
                rx = start as f32 * CW,
                ry = y as f32 * CH,
                rw = (x - start) as f32 * CW,
                rh = CH,
                c = color,
            ));
        }
    }

    for y in 0..rows {
        for x in 0..cols {
            let cell = &buf[(x as u16, y as u16)];
            let sym = cell.symbol();
            if sym.is_empty() || sym == " " {
                continue;
            }
            let fg = fg_hex(cell.fg);
            let weight = if cell.modifier.contains(Modifier::BOLD) {
                " font-weight=\"bold\""
            } else {
                ""
            };
            let decoration = if cell.modifier.contains(Modifier::UNDERLINED) {
                " text-decoration=\"underline\""
            } else {
                ""
            };
            out.push_str(&format!(
                "<text x=\"{tx:.2}\" y=\"{ty:.2}\" fill=\"{fg}\"{weight}{decoration}>{ch}</text>\n",
                tx = x as f32 * CW,
                ty = (y as f32 + 0.78) * CH,
                fg = fg,
                weight = weight,
                decoration = decoration,
                ch = escape(sym),
            ));
        }
    }

    out.push_str("</svg>\n");
    out
}

fn bg_hex(color: Color) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Reset => BG_RESET.into(),
        Color::Black => "#000000".into(),
        Color::Red => "#800000".into(),
        Color::Green => "#008000".into(),
        Color::Yellow => "#808000".into(),
        Color::Blue => "#000080".into(),
        Color::Magenta => "#800080".into(),
        Color::Cyan => "#008080".into(),
        Color::Gray => "#c0c0c0".into(),
        Color::DarkGray => "#808080".into(),
        Color::LightRed => "#ff0000".into(),
        Color::LightGreen => "#00ff00".into(),
        Color::LightYellow => "#ffff00".into(),
        Color::LightBlue => "#0000ff".into(),
        Color::LightMagenta => "#ff00ff".into(),
        Color::LightCyan => "#00ffff".into(),
        Color::White => "#ffffff".into(),
        Color::Indexed(_) => BG_RESET.into(),
    }
}

fn fg_hex(color: Color) -> String {
    match color {
        Color::Reset => FG_RESET.into(),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Black => "#000000".into(),
        Color::Red => "#cd3136".into(),
        Color::Green => "#4ec9b0".into(),
        Color::Yellow => "#dcdcaa".into(),
        Color::Blue => "#569cd6".into(),
        Color::Magenta => "#c586c0".into(),
        Color::Cyan => "#4fc1ff".into(),
        Color::Gray => "#9cdcfe".into(),
        Color::DarkGray => "#808080".into(),
        Color::LightRed => "#f14c4c".into(),
        Color::LightGreen => "#6a9955".into(),
        Color::LightYellow => "#d7ba7d".into(),
        Color::LightBlue => "#75beff".into(),
        Color::LightMagenta => "#ce9178".into(),
        Color::LightCyan => "#b5cea8".into(),
        Color::White => "#ffffff".into(),
        Color::Indexed(_) => FG_RESET.into(),
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
