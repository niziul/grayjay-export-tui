use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use clap::Parser;
use color_eyre::eyre::WrapErr;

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
    ///
    /// When omitted, the newest matching export_*.zip in the current
    /// directory is used. Pass .ezip backups explicitly.
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,

    /// Tick rate, i.e. number of ticks per second
    #[arg(short, long, value_name = "FLOAT", default_value_t = 4.0)]
    pub tick_rate: f64,

    /// Frame rate, i.e. number of frames per second
    #[arg(short = 'F', long, value_name = "FLOAT", default_value_t = 30.0)]
    pub frame_rate: f64,
}

const VERSION_MESSAGE: &str = env!("CARGO_PKG_VERSION");
const GIT_SHA: Option<&str> = option_env!("VERGEN_GIT_SHA");

pub fn version() -> String {
    format_version(VERSION_MESSAGE, GIT_SHA)
}

fn format_version(version: &str, sha: Option<&str>) -> String {
    let author = clap::crate_authors!();
    let config_dir_path = get_config_dir().display().to_string();
    let data_dir_path = get_data_dir().display().to_string();
    let git = short_git_sha(sha);

    format!(
        "{version} (git {git})\n\nAuthors: {author}\n\nConfig directory: {config_dir_path}\nData directory: {data_dir_path}"
    )
}

/// Short form of the build Git SHA, or `unknown` when the checkout has none.
fn short_git_sha(sha: Option<&str>) -> String {
    match sha.map(str::trim).filter(|sha| !sha.is_empty()) {
        Some(sha) => sha.chars().take(7).collect(),
        None => "unknown".to_string(),
    }
}

/// How startup should proceed once the path argument and the current
/// directory have been considered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Startup {
    /// Open this archive directly.
    Open(PathBuf),
    /// No archive was supplied or discovered; show the welcome menu.
    Welcome,
}

/// Route startup: an explicit path always wins, then the newest discoverable
/// export, otherwise the welcome menu.
pub fn resolve_startup(path: Option<PathBuf>, dir: &Path) -> color_eyre::Result<Startup> {
    match path {
        Some(path) => Ok(Startup::Open(path)),
        None => Ok(match discover_export_option(dir)? {
            Some(path) => Startup::Open(path),
            None => Startup::Welcome,
        }),
    }
}

/// Actionable error for a non-interactive start with nothing to open.
pub fn no_export_error(dir: &Path) -> color_eyre::Report {
    color_eyre::eyre::eyre!(
        "no export_*.zip found in {}. Pass an export path explicitly, for example:\n  grayjay-export-tui path/to/export.zip\nUnencrypted .ezip backups must also be passed explicitly.",
        dir.display()
    )
}

/// Return the newest matching export, or `None` when the directory has no match.
/// Newest `export_*.zip` in `dir`, or `None` when nothing matches.
///
/// Files whose names contain a parseable `export_YYYY-MM-DD_HHMM[SS].zip`
/// timestamp are ranked by that timestamp. Files without one are still
/// candidates but only fall back to modification time, after every file with a
/// parsed timestamp. Non-matching files and `.ezip` backups are ignored, so an
/// encrypted backup is never opened implicitly.
pub fn discover_export_option(dir: &Path) -> color_eyre::Result<Option<PathBuf>> {
    let entries = fs::read_dir(dir)
        .wrap_err_with(|| format!("failed to read directory {}", dir.display()))?;

    let mut candidates = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("export_") || !name.ends_with(".zip") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        candidates.push(Candidate {
            path: entry.path(),
            timestamp: parse_export_timestamp(&name),
            modified,
        });
    }

    let newest = candidates.into_iter().max_by(|a, b| {
        candidate_key(a)
            .cmp(&candidate_key(b))
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(newest.map(|candidate| candidate.path))
}

struct Candidate {
    path: PathBuf,
    timestamp: Option<u64>,
    modified: u64,
}

/// Files with a parsed timestamp always rank above timestamp-less files, then
/// the timestamp decides; modification time only breaks ties or ranks the
/// timestamp-less group.
fn candidate_key(candidate: &Candidate) -> (bool, u64, u64) {
    (
        candidate.timestamp.is_some(),
        candidate.timestamp.unwrap_or(0),
        candidate.modified,
    )
}

/// Parse `export_YYYY-MM-DD_HHMM.zip` or `export_YYYY-MM-DD_HHMMSS.zip` into a
/// sortable number. Returns `None` for any other name or an out-of-range field.
fn parse_export_timestamp(name: &str) -> Option<u64> {
    let stem = name.strip_prefix("export_")?.strip_suffix(".zip")?;
    let (date, time) = stem.split_once('_')?;
    if !time.is_ascii() {
        return None;
    }

    let mut date_parts = date.split('-');
    let year = parse_number(date_parts.next()?, 4)?;
    let month = parse_number(date_parts.next()?, 2)?;
    let day = parse_number(date_parts.next()?, 2)?;
    if date_parts.next().is_some() {
        return None;
    }
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let (hour, minute, second) = match time.len() {
        4 => (
            parse_number(&time[..2], 2)?,
            parse_number(&time[2..], 2)?,
            0,
        ),
        6 => (
            parse_number(&time[..2], 2)?,
            parse_number(&time[2..4], 2)?,
            parse_number(&time[4..], 2)?,
        ),
        _ => return None,
    };
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let mut value = u64::from(year);
    for part in [month, day, hour, minute, second] {
        value = value * 100 + u64::from(part);
    }
    Some(value)
}

fn parse_number(value: &str, width: usize) -> Option<u32> {
    if value.len() != width || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("grayjay-cli-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(dir: &Path, name: &str, modified: u64) -> PathBuf {
        let path = dir.join(name);
        let file = fs::File::create(&path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(modified))
            .unwrap();
        path
    }

    #[test]
    fn explicit_path_wins_even_when_missing() {
        let explicit = PathBuf::from("definitely/missing/export.zip");
        let resolved = resolve_startup(Some(explicit.clone()), Path::new(".")).unwrap();
        assert_eq!(resolved, Startup::Open(explicit));
    }

    #[test]
    fn newest_parsed_timestamp_wins_over_modification_time() {
        let dir = scratch("newest");
        let old_timestamp_new_mtime = touch(&dir, "export_2026-01-01_0900.zip", 9_000);
        let new_timestamp_old_mtime = touch(&dir, "export_2026-02-01_0900.zip", 1_000);
        assert_eq!(
            discover_export_option(&dir).unwrap().unwrap(),
            new_timestamp_old_mtime
        );
        assert_ne!(
            discover_export_option(&dir).unwrap().unwrap(),
            old_timestamp_new_mtime
        );
        assert_eq!(
            resolve_startup(None, &dir).unwrap(),
            Startup::Open(new_timestamp_old_mtime)
        );
    }

    #[test]
    fn malformed_timestamps_fall_back_to_modification_time() {
        let dir = scratch("malformed");
        let timestamped = touch(&dir, "export_2026-01-01_0900.zip", 1_000);
        touch(&dir, "export_notes.zip", 5_000);
        assert_eq!(discover_export_option(&dir).unwrap().unwrap(), timestamped);

        let dir = scratch("malformed-only");
        touch(&dir, "export_old.zip", 2_000);
        let newest = touch(&dir, "export_new.zip", 3_000);
        assert_eq!(discover_export_option(&dir).unwrap().unwrap(), newest);
    }

    #[test]
    fn non_matching_files_and_ezip_are_ignored() {
        let dir = scratch("ignore");
        let expected = touch(&dir, "export_2026-05-05_1200.zip", 1_000);
        touch(&dir, "other.zip", 9_000);
        touch(&dir, "export_2026-13-40_9999.zip", 9_000);
        touch(&dir, "export_2099-01-01_0000.ezip", 9_000);
        touch(&dir, "export_2026-06-06_1200.zip.part", 9_000);
        assert_eq!(discover_export_option(&dir).unwrap().unwrap(), expected);
    }

    #[test]
    fn no_candidates_routes_to_the_welcome_menu() {
        let dir = scratch("empty");
        assert_eq!(resolve_startup(None, &dir).unwrap(), Startup::Welcome);

        let error = no_export_error(&dir).to_string();
        assert!(error.contains("no export_*.zip"), "{error}");
        assert!(error.contains("Pass an export path explicitly"), "{error}");
        assert!(
            error.contains("grayjay-export-tui path/to/export.zip"),
            "{error}"
        );
        assert!(!error.contains("export_2026"), "{error}");
        assert!(error.contains(".ezip"), "{error}");
    }

    #[test]
    fn unreadable_directory_is_an_error_not_a_welcome_menu() {
        let dir = scratch("unreadable");
        let file = touch(&dir, "not-a-directory", 100);

        let error = discover_export_option(&file).unwrap_err().to_string();
        assert!(error.contains("failed to read directory"), "{error}");
        assert!(resolve_startup(None, &file).is_err());
    }

    #[test]
    fn optional_discovery_returns_none_when_no_export_matches() {
        let dir = scratch("optional-empty");
        touch(&dir, "backup.zip", 100);
        touch(&dir, "export_2026-01-01_1200.ezip", 200);
        assert_eq!(discover_export_option(&dir).unwrap(), None);
    }

    #[test]
    fn timestamps_are_parsed_and_validated() {
        let morning = parse_export_timestamp("export_2026-01-01_0900.zip").unwrap();
        let evening = parse_export_timestamp("export_2026-01-01_1730.zip").unwrap();
        let with_seconds = parse_export_timestamp("export_2026-01-01_173001.zip").unwrap();
        assert!(evening > morning);
        assert!(with_seconds > evening);

        for name in [
            "export_2026-13-01_0900.zip",
            "export_2026-01-32_0900.zip",
            "export_2026-01-01_2400.zip",
            "export_2026-01-01_0960.zip",
            "export_2026-1-01_0900.zip",
            "export_2026-01-01.zip",
            "notes.zip",
        ] {
            assert_eq!(parse_export_timestamp(name), None, "{name}");
        }
    }

    #[test]
    fn version_uses_a_short_sha_and_unknown_fallback() {
        let with_sha = format_version("1.2.3", Some("0123456789abcdef"));
        assert!(with_sha.starts_with("1.2.3 (git 0123456)"), "{with_sha}");
        assert!(!with_sha.contains("01234567"), "{with_sha}");

        let without_sha = format_version("1.2.3", None);
        assert!(without_sha.contains("(git unknown)"), "{without_sha}");

        let blank_sha = format_version("1.2.3", Some("   "));
        assert!(blank_sha.contains("(git unknown)"), "{blank_sha}");
    }
}
