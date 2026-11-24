use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeName {
    #[default]
    Midnight,
    Forest,
    Ember,
    Mono,
}

impl ThemeName {
    pub const ALL: [Self; 4] = [Self::Midnight, Self::Forest, Self::Ember, Self::Mono];

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "forest" | "green" => Self::Forest,
            "ember" | "sunset" => Self::Ember,
            "mono" | "gray" | "grey" | "grayscale" => Self::Mono,
            _ => Self::Midnight,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Midnight => "Midnight",
            Self::Forest => "Forest",
            Self::Ember => "Ember",
            Self::Mono => "Mono",
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|name| *name == self)
            .unwrap_or_default();
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub fn previous(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|name| *name == self)
            .unwrap_or_default();
        Self::ALL[(index + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub name: ThemeName,
    pub accent: Color,
    pub accent_alt: Color,
    pub banner: Color,
    pub banner_alt: Color,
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
        match name {
            ThemeName::Midnight => Self {
                name,
                accent: Color::Cyan,
                accent_alt: Color::LightBlue,
                banner: Color::Cyan,
                banner_alt: Color::LightBlue,
                title: Color::Yellow,
                border: Color::Blue,
                text: Color::White,
                muted: Color::DarkGray,
                selected_bg: Color::DarkGray,
                success: Color::Green,
                error: Color::LightRed,
                popup_bg: Color::Black,
            },
            ThemeName::Forest => Self {
                name,
                accent: Color::Green,
                accent_alt: Color::LightGreen,
                banner: Color::LightGreen,
                banner_alt: Color::Green,
                title: Color::Yellow,
                border: Color::DarkGray,
                text: Color::White,
                muted: Color::Gray,
                selected_bg: Color::DarkGray,
                success: Color::LightGreen,
                error: Color::Red,
                popup_bg: Color::Black,
            },
            ThemeName::Ember => Self {
                name,
                accent: Color::Yellow,
                accent_alt: Color::LightRed,
                banner: Color::Yellow,
                banner_alt: Color::LightRed,
                title: Color::LightYellow,
                border: Color::DarkGray,
                text: Color::White,
                muted: Color::Gray,
                selected_bg: Color::DarkGray,
                success: Color::LightGreen,
                error: Color::Red,
                popup_bg: Color::Black,
            },
            ThemeName::Mono => Self {
                name,
                accent: Color::White,
                accent_alt: Color::Gray,
                banner: Color::White,
                banner_alt: Color::Gray,
                title: Color::White,
                border: Color::DarkGray,
                text: Color::White,
                muted: Color::DarkGray,
                selected_bg: Color::DarkGray,
                success: Color::White,
                error: Color::LightRed,
                popup_bg: Color::Black,
            },
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::new(ThemeName::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_theme_names_case_insensitively() {
        assert_eq!(ThemeName::parse(" FOREST "), ThemeName::Forest);
        assert_eq!(ThemeName::parse("sunset"), ThemeName::Ember);
        assert_eq!(ThemeName::parse("grey"), ThemeName::Mono);
        assert_eq!(ThemeName::parse("unknown"), ThemeName::Midnight);
    }

    #[test]
    fn cycles_and_steps_back_through_all_themes() {
        let mut theme = ThemeName::Midnight;
        for expected in ThemeName::ALL {
            assert_eq!(theme, expected);
            theme = theme.next();
        }
        assert_eq!(theme, ThemeName::Midnight);
        assert_eq!(ThemeName::Midnight.previous(), ThemeName::Mono);
    }

    #[test]
    fn themes_have_distinct_accents() {
        let accents: Vec<_> = ThemeName::ALL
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
