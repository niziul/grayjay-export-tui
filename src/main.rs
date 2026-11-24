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
mod theme;
mod tui;

#[tokio::main]
async fn main() -> color_eyre::Result<()> {
    crate::errors::init()?;
    crate::logging::init()?;

    let args = Cli::parse();
    let archive = model::ExportArchive::load(&args.path)
        .wrap_err_with(|| format!("failed to load export from {}", args.path.display()))?;

    let mut app = App::new(args.tick_rate, args.frame_rate, archive, args.path)?;
    app.run().await?;
    Ok(())
}
