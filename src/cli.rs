use std::path::PathBuf;

use clap::Parser;

use crate::config::{get_config_dir, get_data_dir};

#[derive(Parser, Debug, Clone)]
#[command(
    name = "grayjay-export-tui",
    author,
    version = version(),
    about = "View, add, and edit Grayjay export archives"
)]
pub struct Cli {
    /// Path to the export zip or an unencrypted .ezip auto-backup
    #[arg(value_name = "PATH", default_value = "export_2026-11-20_1531.zip")]
    pub path: PathBuf,

    /// Tick rate, i.e. number of ticks per second
    #[arg(short, long, value_name = "FLOAT", default_value_t = 4.0)]
    pub tick_rate: f64,

    /// Frame rate, i.e. number of frames per second
    #[arg(short = 'F', long, value_name = "FLOAT", default_value_t = 30.0)]
    pub frame_rate: f64,
}

const VERSION_MESSAGE: &str = env!("CARGO_PKG_VERSION");

pub fn version() -> String {
    let author = clap::crate_authors!();
    let config_dir_path = get_config_dir().display().to_string();
    let data_dir_path = get_data_dir().display().to_string();

    format!(
        "{VERSION_MESSAGE}\n\nAuthors: {author}\n\nConfig directory: {config_dir_path}\nData directory: {data_dir_path}"
    )
}
