use std::{collections::BTreeMap, env, fs, path::PathBuf, sync::LazyLock};

use ratatui::style::Color;

/// A theme selectable by the UI.
///
/// Built-in themes occupy the first four indices; Omarchy themes follow, first
/// the palettes compiled in from `colors.toml` snapshots and then whatever is
/// installed under `~/.config/omarchy/themes` at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThemeName(usize);

impl Default for ThemeName {
    fn default() -> Self {
        Self::MIDNIGHT
    }
}

impl ThemeName {
    pub const MIDNIGHT: Self = Self(0);
    pub const FOREST: Self = Self(1);
    pub const EMBER: Self = Self(2);
    pub const MONO: Self = Self(3);

    /// Every theme available in this session, built-ins first.
    #[cfg(test)]
    pub fn all() -> Vec<Self> {
        (0..THEMES.len()).map(Self).collect()
    }

    /// Theme at `index`, clamped to the available range.
    pub fn at(index: usize) -> Self {
        Self(index.min(THEMES.len().saturating_sub(1)))
    }

    /// Resolve a configured name to a theme.
    ///
    /// Accepts built-in aliases (`forest`/`green`, `ember`/`sunset`,
    /// `mono`/`gray`), any installed Omarchy theme (`lawson-night`,
    /// `snow_black`, ...), and `omarchy`/`auto`/`active` for the theme the
    /// desktop is currently using. Unknown names fall back to Midnight.
    pub fn parse(raw: &str) -> Self {
        let name = normalize(raw);
        if matches!(name.as_str(), "omarchy" | "auto" | "active") {
            return Self::active();
        }
        let alias = match name.as_str() {
            "green" => "forest",
            "sunset" => "ember",
            "gray" | "grey" | "grayscale" => "mono",
            other => other,
        };
        Self::find(alias).unwrap_or(Self::MIDNIGHT)
    }

    /// Find a theme by name, ignoring case and `-`/`_`/space differences.
    pub fn find(name: &str) -> Option<Self> {
        let wanted = normalize(name);
        THEMES
            .iter()
            .position(|theme| normalize(&theme.label) == wanted)
            .map(Self)
    }

    /// The theme Omarchy currently has applied, when it can be detected.
    pub fn active() -> Self {
        active_omarchy_name()
            .and_then(|name| Self::find(&name))
            .unwrap_or(Self::MIDNIGHT)
    }

    pub fn label(self) -> &'static str {
        THEMES
            .get(self.0)
            .map(|theme| theme.label.as_str())
            .unwrap_or("Midnight")
    }

    pub fn next(self) -> Self {
        Self((self.0 + 1) % THEMES.len())
    }

    pub fn previous(self) -> Self {
        Self((self.0 + THEMES.len() - 1) % THEMES.len())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub name: ThemeName,
    pub accent: Color,
    pub accent_alt: Color,
    pub banner: Color,
    pub title: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub selected_bg: Color,
    pub success: Color,
    pub error: Color,
    pub popup_bg: Color,
}

impl Theme {
    pub fn new(name: ThemeName) -> Self {
        THEMES
            .get(name.0)
            .map(|theme| theme.theme)
            .unwrap_or_else(|| {
                THEMES
                    .first()
                    .map(|theme| theme.theme)
                    .unwrap_or_else(|| Theme {
                        name: ThemeName::MIDNIGHT,
                        accent: Color::Cyan,
                        accent_alt: Color::LightBlue,
                        banner: Color::Cyan,
                        title: Color::Yellow,
                        border: Color::Blue,
                        text: Color::White,
                        muted: Color::DarkGray,
                        selected_bg: Color::DarkGray,
                        success: Color::Green,
                        error: Color::LightRed,
                        popup_bg: Color::Black,
                    })
            })
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::new(ThemeName::default())
    }
}

struct ThemeDef {
    label: String,
    theme: Theme,
}

impl ThemeDef {
    fn new(label: &str, theme: Theme) -> Self {
        Self {
            label: label.to_string(),
            theme,
        }
    }
}

static THEMES: LazyLock<Vec<ThemeDef>> = LazyLock::new(build_themes);

fn build_themes() -> Vec<ThemeDef> {
    let mut themes = vec![
        ThemeDef::new(
            "Midnight",
            Theme {
                name: ThemeName::MIDNIGHT,
                accent: Color::Cyan,
                accent_alt: Color::LightBlue,
                banner: Color::Cyan,
                title: Color::Yellow,
                border: Color::Blue,
                text: Color::White,
                muted: Color::DarkGray,
                selected_bg: Color::DarkGray,
                success: Color::Green,
                error: Color::LightRed,
                popup_bg: Color::Black,
            },
        ),
        ThemeDef::new(
            "Forest",
            Theme {
                name: ThemeName::FOREST,
                accent: Color::Green,
                accent_alt: Color::LightGreen,
                banner: Color::LightGreen,
                title: Color::Yellow,
                border: Color::DarkGray,
                text: Color::White,
                muted: Color::Gray,
                selected_bg: Color::DarkGray,
                success: Color::LightGreen,
                error: Color::Red,
                popup_bg: Color::Black,
            },
        ),
        ThemeDef::new(
            "Ember",
            Theme {
                name: ThemeName::EMBER,
                accent: Color::Yellow,
                accent_alt: Color::LightRed,
                banner: Color::Yellow,
                title: Color::LightYellow,
                border: Color::DarkGray,
                text: Color::White,
                muted: Color::Gray,
                selected_bg: Color::DarkGray,
                success: Color::LightGreen,
                error: Color::Red,
                popup_bg: Color::Black,
            },
        ),
        ThemeDef::new(
            "Mono",
            Theme {
                name: ThemeName::MONO,
                accent: Color::White,
                accent_alt: Color::Gray,
                banner: Color::White,
                title: Color::White,
                border: Color::DarkGray,
                text: Color::White,
                muted: Color::DarkGray,
                selected_bg: Color::DarkGray,
                success: Color::White,
                error: Color::LightRed,
                popup_bg: Color::Black,
            },
        ),
    ];

    // Compiled-in snapshots so the known Omarchy themes also work when the
    // theme directory is missing; installed copies below take precedence.
    for &(label, palette) in OMARCHY_PALETTES {
        themes.push(ThemeDef::new(label, palette.theme()));
    }

    for (label, theme) in discover_omarchy_themes() {
        upsert_theme(&mut themes, &label, theme);
    }
    if let Some((label, theme)) = active_omarchy_theme() {
        upsert_theme(&mut themes, &label, theme);
    }

    for (index, theme) in themes.iter_mut().enumerate() {
        theme.theme.name = ThemeName(index);
    }
    themes
}

fn upsert_theme(themes: &mut Vec<ThemeDef>, label: &str, theme: Theme) {
    let normalized = normalize(label);
    if let Some(existing) = themes
        .iter_mut()
        .find(|existing| normalize(&existing.label) == normalized)
    {
        existing.theme = theme;
    } else {
        themes.push(ThemeDef::new(label, theme));
    }
}

fn normalize(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace([' ', '_'], "-")
}

fn discover_omarchy_themes() -> Vec<(String, Theme)> {
    let dir = omarchy_config_dir().join("themes");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut themes: Vec<(String, Theme)> = entries
        .flatten()
        .filter_map(|entry| {
            let label = entry.file_name().into_string().ok()?;
            let text = fs::read_to_string(entry.path().join("colors.toml")).ok()?;
            let colors = parse_colors(&text);
            Some((label, theme_from_colors(&colors)?))
        })
        .collect();
    themes.sort_by(|a, b| a.0.cmp(&b.0));
    themes
}

fn active_omarchy_theme() -> Option<(String, Theme)> {
    let label = active_omarchy_name()?;
    let candidates = [
        omarchy_state_dir().join("current/theme/colors.toml"),
        omarchy_config_dir().join("current/theme/colors.toml"),
        omarchy_config_dir()
            .join("themes")
            .join(&label)
            .join("colors.toml"),
    ];
    for path in candidates {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        if let Some(theme) = theme_from_colors(&parse_colors(&text)) {
            return Some((label, theme));
        }
    }
    None
}

fn active_omarchy_name() -> Option<String> {
    let state = omarchy_state_dir().join("current");
    for dir in [state, omarchy_config_dir().join("current")] {
        if let Ok(name) = fs::read_to_string(dir.join("theme.name")) {
            let name = name.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
        if let Ok(target) = fs::read_link(dir.join("theme"))
            && let Some(name) = target.file_name().and_then(|name| name.to_str())
        {
            return Some(name.to_string());
        }
    }
    None
}

fn omarchy_config_dir() -> PathBuf {
    base_dir("XDG_CONFIG_HOME", ".config").join("omarchy")
}

fn omarchy_state_dir() -> PathBuf {
    base_dir("XDG_STATE_HOME", ".local/state").join("omarchy")
}

fn base_dir(variable: &str, fallback: &str) -> PathBuf {
    env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(fallback))
}

fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Parse an Omarchy `colors.toml` into named colors, ignoring comments,
/// sections, and non-hex values such as `rgba(...)`.
fn parse_colors(text: &str) -> BTreeMap<String, Color> {
    let mut colors = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        if let Some(color) = parse_hex(value) {
            colors.insert(key.to_string(), color);
        }
    }
    colors
}

fn parse_hex(raw: &str) -> Option<Color> {
    let start = raw.find('#')?;
    let digits: String = raw[start + 1..].chars().take(6).collect();
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&digits[range], 16).ok();
    Some(Color::Rgb(channel(0..2)?, channel(2..4)?, channel(4..6)?))
}

fn theme_from_colors(colors: &BTreeMap<String, Color>) -> Option<Theme> {
    let pick = |keys: &[&str]| keys.iter().find_map(|key| colors.get(*key).copied());

    let accent = pick(&["accent", "color4", "foreground", "color7"])?;
    let popup_bg = pick(&["background", "dark_background", "color0"]).unwrap_or(Color::Black);
    Some(Theme {
        // Reassigned by build_themes once the final index is known.
        name: ThemeName::MIDNIGHT,
        accent,
        accent_alt: pick(&["bright_blue", "blue", "color4", "accent"]).unwrap_or(accent),
        banner: accent,
        title: pick(&["bright_yellow", "yellow", "orange", "color3", "accent"]).unwrap_or(accent),
        border: pick(&["blue", "cyan", "color4", "accent"]).unwrap_or(accent),
        text: pick(&["foreground", "color7", "light_foreground"]).unwrap_or(Color::White),
        muted: pick(&["muted", "dark_foreground", "color8"]).unwrap_or(Color::Gray),
        selected_bg: pick(&[
            "lighter_background",
            "color8",
            "selection",
            "selection_background",
        ])
        .unwrap_or_else(|| lighten(popup_bg, 0.18)),
        success: pick(&["bright_green", "green", "color2"]).unwrap_or(accent),
        error: pick(&["red", "bright_red", "color1"]).unwrap_or(Color::LightRed),
        popup_bg,
    })
}

fn lighten(color: Color, amount: f32) -> Color {
    let Color::Rgb(r, g, b) = color else {
        return Color::DarkGray;
    };
    let lift = |channel: u8| (channel as f32 + (255.0 - channel as f32) * amount).round() as u8;
    Color::Rgb(lift(r), lift(g), lift(b))
}

/// A resolved palette from a compiled-in Omarchy theme snapshot.
#[derive(Clone, Copy)]
struct HexPalette {
    accent: &'static str,
    accent_alt: &'static str,
    banner: &'static str,
    title: &'static str,
    border: &'static str,
    text: &'static str,
    muted: &'static str,
    selected_bg: &'static str,
    success: &'static str,
    error: &'static str,
    popup_bg: &'static str,
}

impl HexPalette {
    fn theme(self) -> Theme {
        let color = |hex: &str, fallback: Color| parse_hex(hex).unwrap_or(fallback);
        Theme {
            name: ThemeName::MIDNIGHT,
            accent: color(self.accent, Color::Cyan),
            accent_alt: color(self.accent_alt, Color::LightBlue),
            banner: color(self.banner, Color::Cyan),
            title: color(self.title, Color::Yellow),
            border: color(self.border, Color::Blue),
            text: color(self.text, Color::White),
            muted: color(self.muted, Color::Gray),
            selected_bg: color(self.selected_bg, Color::DarkGray),
            success: color(self.success, Color::Green),
            error: color(self.error, Color::LightRed),
            popup_bg: color(self.popup_bg, Color::Black),
        }
    }
}

#[rustfmt::skip]
const OMARCHY_PALETTES: &[(&str, HexPalette)] = &[
    ("aether", HexPalette {
        accent: "#ac6d66", accent_alt: "#cb7d75", banner: "#ac6d66", title: "#ffe786", border: "#ac6d66",
        text: "#ba9d85", muted: "#5e5e58", selected_bg: "#21211a", success: "#fcd47c", error: "#b98b68", popup_bg: "#080800",
    }),
    ("batou", HexPalette {
        accent: "#605d5b", accent_alt: "#b7a798", banner: "#605d5b", title: "#8f4445", border: "#605d5b",
        text: "#a4a4a4", muted: "#626a78", selected_bg: "#1a1a1e", success: "#637380", error: "#e19e74", popup_bg: "#121212",
    }),
    ("blade", HexPalette {
        accent: "#d0a267", accent_alt: "#becbdc", banner: "#d0a267", title: "#ebcd9c", border: "#9daebf",
        text: "#e5dccc", muted: "#a2978d", selected_bg: "#262120", success: "#c6cdb4", error: "#d1847c", popup_bg: "#161414",
    }),
    ("europeana", HexPalette {
        accent: "#ac6d66", accent_alt: "#cb7d75", banner: "#ac6d66", title: "#ffe786", border: "#ac6d66",
        text: "#ba9d85", muted: "#5e5e58", selected_bg: "#21211a", success: "#fcd47c", error: "#b98b68", popup_bg: "#080800",
    }),
    ("fireside", HexPalette {
        accent: "#b8b8b6", accent_alt: "#cdcbc9", banner: "#b8b8b6", title: "#c8c3b8", border: "#b8b8b6",
        text: "#f0f2f5", muted: "#5a606b", selected_bg: "#111f37", success: "#9eaca1", error: "#e06b58", popup_bg: "#0a1220",
    }),
    ("ghost-pastel", HexPalette {
        accent: "#979fec", accent_alt: "#979fec", banner: "#979fec", title: "#e095b5", border: "#979fec",
        text: "#ffffff", muted: "#836f79", selected_bg: "#836f79", success: "#648ed0", error: "#b37580", popup_bg: "#070506",
    }),
    ("golden-brown", HexPalette {
        accent: "#c3a983", accent_alt: "#c3a983", banner: "#c3a983", title: "#dec8a7", border: "#c3a983",
        text: "#c3a983", muted: "#57462c", selected_bg: "#57462c", success: "#dec8a7", error: "#a88c62", popup_bg: "#0f0b05",
    }),
    ("inkypinky", HexPalette {
        accent: "#7c7ca8", accent_alt: "#bcbcd4", banner: "#7c7ca8", title: "#e3aebf", border: "#7c7ca8",
        text: "#c8c8c8", muted: "#817d91", selected_bg: "#222030", success: "#d1d9e4", error: "#ea90a8", popup_bg: "#13131d",
    }),
    ("lawson-night", HexPalette {
        accent: "#89b4fa", accent_alt: "#89b4fa", banner: "#89b4fa", title: "#f9e2af", border: "#89b4fa",
        text: "#cdd6f4", muted: "#45475a", selected_bg: "#353543", success: "#a6e3a1", error: "#f38ba8", popup_bg: "#1e1e2e",
    }),
    ("nes", HexPalette {
        accent: "#9a9d9a", accent_alt: "#cecfc9", banner: "#9a9d9a", title: "#cecfc9", border: "#9a9d9a",
        text: "#cecfc9", muted: "#525351", selected_bg: "#1f1f1f", success: "#cecfc9", error: "#d93f37", popup_bg: "#101010",
    }),
    ("retro-82", HexPalette {
        accent: "#faa968", accent_alt: "#fbb986", banner: "#faa968", title: "#ed9563", border: "#faa968",
        text: "#f6dcac", muted: "#57898a", selected_bg: "#57898a", success: "#35a2a7", error: "#f85525", popup_bg: "#00172e",
    }),
    ("snow_black", HexPalette {
        accent: "#888888", accent_alt: "#888888", banner: "#888888", title: "#a06666", border: "#888888",
        text: "#ffffff", muted: "#333333", selected_bg: "#333333", success: "#dd9999", error: "#5f8787", popup_bg: "#000000",
    }),
    ("socrates", HexPalette {
        accent: "#d9a55a", accent_alt: "#c0d6e8", banner: "#d9a55a", title: "#edc583", border: "#93b4cc",
        text: "#ddd1b5", muted: "#8e846f", selected_bg: "#2a2620", success: "#9cc4b0", error: "#d4644a", popup_bg: "#1e1b17",
    }),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_theme_names_case_insensitively() {
        assert_eq!(ThemeName::parse(" FOREST "), ThemeName::FOREST);
        assert_eq!(ThemeName::parse("sunset"), ThemeName::EMBER);
        assert_eq!(ThemeName::parse("grey"), ThemeName::MONO);
        assert_eq!(ThemeName::parse("midnight"), ThemeName::MIDNIGHT);
        assert_eq!(
            ThemeName::parse("no-such-theme"),
            ThemeName::MIDNIGHT,
            "unknown names fall back to Midnight"
        );
    }

    #[test]
    fn parses_omarchy_colors_toml() {
        let colors = parse_colors(
            r##"
            # comment
            accent = "#89b4fa"
            background = "#1e1e2e"   # trailing comment
            foreground = "#cdd6f4"
            hyprland_active_border = "rgba(9a9488ee) rgba(222220ee) 45deg"
            color0  = "#000000"
            "##,
        );
        assert_eq!(colors.get("accent"), Some(&Color::Rgb(0x89, 0xb4, 0xfa)));
        assert_eq!(
            colors.get("background"),
            Some(&Color::Rgb(0x1e, 0x1e, 0x2e))
        );
        assert!(!colors.contains_key("hyprland_active_border"));
    }

    #[test]
    fn maps_omarchy_palette_to_theme() {
        let colors = parse_colors(
            r##"
            accent = "#89b4fa"
            background = "#1e1e2e"
            foreground = "#cdd6f4"
            muted = "#45475a"
            lighter_background = "#353543"
            red = "#f38ba8"
            bright_green = "#a6e3a1"
            "##,
        );
        let theme = theme_from_colors(&colors).expect("palette should resolve");
        assert_eq!(theme.accent, Color::Rgb(0x89, 0xb4, 0xfa));
        assert_eq!(theme.popup_bg, Color::Rgb(0x1e, 0x1e, 0x2e));
        assert_eq!(theme.text, Color::Rgb(0xcd, 0xd6, 0xf4));
        assert_eq!(theme.selected_bg, Color::Rgb(0x35, 0x35, 0x43));
        assert_eq!(theme.error, Color::Rgb(0xf3, 0x8b, 0xa8));
    }

    #[test]
    fn builtin_names_resolve_to_themselves() {
        for (name, label) in [
            (ThemeName::MIDNIGHT, "Midnight"),
            (ThemeName::FOREST, "Forest"),
            (ThemeName::EMBER, "Ember"),
            (ThemeName::MONO, "Mono"),
        ] {
            assert_eq!(ThemeName::parse(label), name);
            assert_eq!(name.label(), label);
            assert_eq!(Theme::new(name).name, name);
        }
    }

    #[test]
    fn cycles_and_steps_back_through_all_themes() {
        let all = ThemeName::all();
        let first = all[0];
        let last = *all.last().expect("at least the built-ins exist");
        let mut theme = first;
        for expected in &all {
            assert_eq!(&theme, expected);
            theme = theme.next();
        }
        assert_eq!(theme, first);
        assert_eq!(first.previous(), last);
    }

    #[test]
    fn builtin_themes_have_distinct_accents() {
        let accents: Vec<_> = [
            ThemeName::MIDNIGHT,
            ThemeName::FOREST,
            ThemeName::EMBER,
            ThemeName::MONO,
        ]
        .iter()
        .map(|name| Theme::new(*name).accent)
        .collect();
        for (i, accent) in accents.iter().enumerate() {
            for other in accents.iter().skip(i + 1) {
                assert_ne!(accent, other);
            }
        }
    }
}
