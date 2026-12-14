use std::io::IsTerminal;

use clap::Parser;
use cli::Cli;
use color_eyre::eyre::WrapErr;

use crate::app::App;

mod action;
mod app;
mod cli;
mod components;
mod config;
mod errors;
mod logging;
mod model;
mod splash;
mod theme;
mod tui;

/// Short name shown by tools that read the kernel task comm field.
///
/// Linux caps that field at 15 bytes, so the 18-character binary name would
/// otherwise show up as `grayjay-export-`.
const PROCESS_NAME: &str = "grayjay-tui";

/// Set the name reported by `ps`/top/`/proc/<pid>/comm`.
fn set_process_name(name: &str) {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `prctl(PR_SET_NAME, ...)` only reads the NUL-terminated string.
        if let Ok(name) = std::ffi::CString::new(name) {
            unsafe {
                libc::prctl(libc::PR_SET_NAME, name.as_ptr(), 0, 0, 0);
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = name;
}

#[tokio::main]
async fn main() -> color_eyre::Result<()> {
    set_process_name(PROCESS_NAME);
    crate::errors::init()?;
    crate::logging::init()?;

    let args = Cli::parse();
    let cwd = std::env::current_dir()?;
    let (archive, path) = match cli::resolve_startup(args.path.clone(), &cwd)? {
        cli::Startup::Open(path) => {
            let archive = load_archive(&path)?;
            (archive, path)
        }
        cli::Startup::Welcome => {
            if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
                return Err(cli::no_export_error(&cwd));
            }
            let config = config::Config::new()?;
            let theme = theme::Theme::new(config.theme_name());
            let mut tui = tui::Tui::new()?
                .tick_rate(args.tick_rate)
                .frame_rate(args.frame_rate);
            tui.enter()?;
            tui.stop()?;
            // Load while the alternate screen is still up, so a slow archive
            // does not flash the shell before the explorer.
            let loaded =
                splash::select_export(&mut tui.terminal, theme).and_then(
                    |selected| match selected {
                        Some(path) => load_archive(&path).map(|archive| Some((archive, path))),
                        None => Ok(None),
                    },
                );
            let exit = tui.exit();
            let loaded = loaded?;
            exit?;
            match loaded {
                Some(loaded) => loaded,
                None => return Ok(()),
            }
        }
    };

    let mut app = App::new(args.tick_rate, args.frame_rate, archive, path)?;
    app.run().await?;
    Ok(())
}

fn load_archive(path: &std::path::Path) -> color_eyre::Result<model::ExportArchive> {
    model::ExportArchive::load(path)
        .wrap_err_with(|| format!("failed to load export from {}", path.display()))
}
