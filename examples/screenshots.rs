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
    fs,
    path::{Path, PathBuf},
};

use color_eyre::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use grayjay_export_tui::{
    components::{Component, explorer::Explorer},
    config::Config,
};
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Buffer,
    style::{Color, Modifier},
};
#[path = "common/demo_archive.rs"]
mod demo_archive;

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
        let mut explorer = Explorer::new(
            demo_archive::demo_archive(),
            PathBuf::from("docs/screenshots/export.zip"),
        );
        explorer.register_config_handler(Config::default())?;
        for _ in 0..index {
            explorer.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::empty()))?;
        }
        save(&mut explorer, &out.join(format!("{slug}.svg")))?;
    }

    println!("wrote screenshots to {}", out.display());
    Ok(())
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
