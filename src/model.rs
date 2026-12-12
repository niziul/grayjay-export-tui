use color_eyre::eyre::{Context, Result, bail};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default)]
pub struct ExportArchive {
    pub export_info: Option<ExportInfo>,
    pub settings: Option<Settings>,
    pub subscriptions: Vec<String>,
    pub playlists: Vec<String>,
    pub watch_later: Vec<Value>,
    pub subscription_groups: Vec<SubscriptionGroup>,
    pub history: Vec<HistoryEntry>,
    pub plugins: BTreeMap<String, String>,
    pub plugin_settings: BTreeMap<String, BTreeMap<String, Option<String>>>,
    pub cache_videos: Vec<CachedVideo>,
    pub cache_channels: Vec<CachedChannel>,
    /// Entries not explicitly modeled, preserved on save.
    pub extra_entries: BTreeMap<String, Vec<u8>>,
    /// Modeled entries that failed to parse, kept verbatim so a save cannot
    /// destroy them. The typed field stays at its default value.
    pub unparsed_entries: BTreeMap<String, Vec<u8>>,
    /// History reconstruction strings that did not parse, kept verbatim.
    pub unparsed_history: Vec<String>,
    /// Subscription-group JSON strings that did not parse, kept verbatim.
    pub unparsed_subscription_groups: Vec<String>,
    /// Human-readable problems found while loading, for the status bar.
    pub load_warnings: Vec<String>,
    /// Header bytes of an unencrypted `.ezip` auto-backup, if the archive was
    /// read from one. Written back in front of the zip so saving preserves the
    /// format Grayjay produced.
    pub source_prefix: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportInfo {
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub did_first_start: Option<bool>,
    pub advanced_settings: Option<bool>,
    pub tabs: Option<Vec<TabSetting>>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

impl Settings {
    /// Unified property view for user-friendly editing.
    /// Known fields are exposed by their serialized/camelCase names.
    pub fn to_property_map(&self) -> BTreeMap<String, Value> {
        let mut m = BTreeMap::new();
        if let Some(v) = self.did_first_start {
            m.insert("didFirstStart".to_string(), Value::Bool(v));
        }
        if let Some(v) = self.advanced_settings {
            m.insert("advancedSettings".to_string(), Value::Bool(v));
        }
        if let Some(v) = &self.tabs {
            m.insert(
                "tabs".to_string(),
                serde_json::to_value(v).unwrap_or(Value::Null),
            );
        }
        for (k, v) in &self.extra {
            m.insert(k.clone(), v.clone());
        }
        m
    }

    pub fn set_property(&mut self, key: &str, value: Value) -> std::result::Result<(), String> {
        match key {
            "didFirstStart" => {
                let b = value
                    .as_bool()
                    .ok_or_else(|| "didFirstStart must be a boolean (true/false)".to_string())?;
                self.did_first_start = Some(b);
                self.extra.remove(key);
            }
            "advancedSettings" => {
                let b = value
                    .as_bool()
                    .ok_or_else(|| "advancedSettings must be a boolean (true/false)".to_string())?;
                self.advanced_settings = Some(b);
                self.extra.remove(key);
            }
            "tabs" => {
                let tabs: Vec<TabSetting> = serde_json::from_value(value)
                    .map_err(|e| format!("tabs must be an array of {{id, enabled}}: {e}"))?;
                self.tabs = Some(tabs);
                self.extra.remove(key);
            }
            _ => {
                self.extra.insert(key.to_string(), value);
            }
        }
        Ok(())
    }

    pub fn remove_property(&mut self, key: &str) -> bool {
        match key {
            "didFirstStart" => {
                let had = self.did_first_start.is_some();
                self.did_first_start = None;
                had
            }
            "advancedSettings" => {
                let had = self.advanced_settings.is_some();
                self.advanced_settings = None;
                had
            }
            "tabs" => {
                let had = self.tabs.is_some();
                self.tabs = None;
                had
            }
            _ => self.extra.remove(key).is_some(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TabSetting {
    pub id: i32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SubscriptionGroup {
    pub id: String,
    pub name: String,
    /// Image can be a URL-based object (url/subscriptionUrl), a preset (presetName), or other shapes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<Value>,
    pub urls: Vec<String>,
    pub last_change: i64,
    pub creation_time: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HistoryEntry {
    pub url: String,
    pub datetime: i64,
    pub position: i64,
    pub title: String,
}

impl HistoryEntry {
    pub fn parse(raw: &str) -> Option<Self> {
        let mut parts = raw.splitn(4, "|||");
        let url = parts.next()?.to_string();
        let datetime = parts.next()?.parse().ok()?;
        let position = parts.next()?.parse().ok()?;
        let title = parts.next()?.to_string();
        Some(Self {
            url,
            datetime,
            position,
            title,
        })
    }

    pub fn to_raw(&self) -> String {
        format!(
            "{}|||{}|||{}|||{}",
            self.url, self.datetime, self.position, self.title
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PlatformId {
    pub platform: String,
    pub value: String,
    pub plugin_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_type: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct Thumbnails {
    pub sources: Vec<ThumbnailSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ThumbnailSource {
    pub url: String,
    pub quality: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoAuthor {
    pub id: Option<PlatformId>,
    pub name: Option<String>,
    pub url: Option<String>,
    pub thumbnail: Option<String>,
    pub subscribers: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CachedVideo {
    pub id: Option<PlatformId>,
    pub name: Option<String>,
    pub thumbnails: Thumbnails,
    pub author: Option<VideoAuthor>,
    pub datetime: i64,
    pub url: Option<String>,
    pub share_url: Option<String>,
    pub duration: Option<i64>,
    pub view_count: Option<i64>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CachedChannel {
    pub id: Option<PlatformId>,
    pub name: Option<String>,
    pub thumbnail: Option<String>,
    pub banner: Option<String>,
    pub subscribers: Option<i64>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub links: Value,
    pub url_alternatives: Vec<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

/// What the archive file looked like when it was loaded or last saved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DiskState {
    /// No file exists at the path.
    #[default]
    Missing,
    /// A file exists; the stamp identifies that particular file.
    Present(DiskStamp),
}

impl DiskState {
    /// Capture the current identity of `path`.
    pub fn capture(path: &Path) -> Result<Self> {
        match std::fs::metadata(path) {
            Ok(metadata) => Ok(Self::Present(DiskStamp::from_metadata(&metadata))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::Missing),
            Err(error) => {
                Err(error).with_context(|| format!("failed to inspect {}", path.display()))
            }
        }
    }
}

/// Identity of one file on disk.
///
/// Besides size and modification time, Unix builds include the device, inode,
/// and change time, so a replaced file or an in-place edit is detected even
/// when the modification time alone would look unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskStamp {
    len: u64,
    modified: Option<(u64, u32)>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    ctime: (i64, i64),
}

impl DiskStamp {
    fn from_metadata(metadata: &std::fs::Metadata) -> Self {
        let modified = metadata.modified().ok().map(system_time_parts);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Self {
                len: metadata.len(),
                modified,
                dev: metadata.dev(),
                ino: metadata.ino(),
                ctime: (metadata.ctime(), metadata.ctime_nsec()),
            }
        }
        #[cfg(not(unix))]
        {
            Self {
                len: metadata.len(),
                modified,
            }
        }
    }
}

fn system_time_parts(time: SystemTime) -> (u64, u32) {
    time.duration_since(UNIX_EPOCH)
        .map(|duration| (duration.as_secs(), duration.subsec_nanos()))
        .unwrap_or((0, 0))
}

/// Result of a guarded save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// The file no longer matched the expected state; nothing was written.
    ChangedOnDisk,
}

impl ExportArchive {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();
        let mut file =
            File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
        let (offset, prefix) =
            ezip_header(&mut file).with_context(|| format!("failed to read {}", path.display()))?;
        file.seek(SeekFrom::Start(offset))
            .with_context(|| format!("failed to seek in {}", path.display()))?;
        let mut zip = zip::ZipArchive::new(file).context("failed to read zip archive")?;

        let mut archive = ExportArchive {
            source_prefix: prefix,
            ..ExportArchive::default()
        };
        let mut warnings: Vec<String> = Vec::new();

        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name()?.to_string();
            let mut bytes = Vec::new();
            entry
                .read_to_end(&mut bytes)
                .with_context(|| format!("failed to read entry {name}"))?;
            let buf = String::from_utf8_lossy(&bytes).to_string();

            // Parse a modeled entry, or keep its bytes and record why not.
            macro_rules! parsed {
                () => {
                    parse_or_keep(
                        &name,
                        &buf,
                        &bytes,
                        &mut archive.unparsed_entries,
                        &mut warnings,
                    )
                };
            }

            match name.as_str() {
                "exportInfo" => archive.export_info = parsed!(),
                "settings" => archive.settings = parsed!(),
                "stores/Subscriptions" => archive.subscriptions = parsed!().unwrap_or_default(),
                "stores/Playlists" => archive.playlists = parsed!().unwrap_or_default(),
                "stores/Watch_later" => archive.watch_later = parsed!().unwrap_or_default(),
                "stores/subscription_groups" => {
                    let raw_groups: Option<Vec<String>> = parsed!();
                    if let Some(raw_groups) = raw_groups {
                        let mut malformed = 0;
                        for raw_group in raw_groups {
                            match serde_json::from_str::<SubscriptionGroup>(&raw_group) {
                                Ok(group) => archive.subscription_groups.push(group),
                                Err(_) => {
                                    malformed += 1;
                                    archive.unparsed_subscription_groups.push(raw_group);
                                }
                            }
                        }
                        if malformed > 0 {
                            warnings.push(format!(
                                "stores/subscription_groups: {malformed} malformed group(s) kept as-is"
                            ));
                        }
                    }
                }
                "stores/history" => {
                    let raw_rows: Option<Vec<String>> = parsed!();
                    if let Some(raw_rows) = raw_rows {
                        let mut malformed = 0;
                        for raw_row in raw_rows {
                            match HistoryEntry::parse(&raw_row) {
                                Some(entry) => archive.history.push(entry),
                                None => {
                                    malformed += 1;
                                    archive.unparsed_history.push(raw_row);
                                }
                            }
                        }
                        if malformed > 0 {
                            warnings.push(format!(
                                "stores/history: {malformed} malformed row(s) kept as-is"
                            ));
                        }
                    }
                }
                "plugins" => archive.plugins = parsed!().unwrap_or_default(),
                "plugin_settings" => archive.plugin_settings = parsed!().unwrap_or_default(),
                "cache_videos" => archive.cache_videos = parsed!().unwrap_or_default(),
                "cache_channels" => archive.cache_channels = parsed!().unwrap_or_default(),
                _ => {
                    archive.extra_entries.insert(name, bytes);
                }
            }
        }

        archive.load_warnings = warnings;
        Ok(archive)
    }

    /// Write the archive next to `path`, then swap it in.
    ///
    /// The new archive is staged in `<path>.tmp` and the previous archive is
    /// copied to `<path>.bak` before the swap, so a crash or a failed write
    /// never leaves a truncated export behind.
    pub fn save<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let path = path.as_ref();
        let temp = self.stage(path)?;
        self.commit(path, &temp)
    }

    /// Save only if the file still matches `expected`.
    ///
    /// The file is checked before staging and again immediately before the
    /// backup and replacement, so a change made while the new zip is being
    /// written is not silently overwritten.
    pub fn save_checked<P: AsRef<Path>>(
        &self,
        path: P,
        expected: &DiskState,
    ) -> Result<SaveOutcome> {
        let path = path.as_ref();
        if DiskState::capture(path)? != *expected {
            return Ok(SaveOutcome::ChangedOnDisk);
        }
        let temp = self.stage(path)?;
        if DiskState::capture(path)? != *expected {
            let _ = std::fs::remove_file(&temp);
            return Ok(SaveOutcome::ChangedOnDisk);
        }
        self.commit(path, &temp)?;
        Ok(SaveOutcome::Saved)
    }

    fn stage(&self, path: &Path) -> Result<PathBuf> {
        let temp = sibling_path(path, ".tmp");
        match self.write_zip(&temp) {
            Ok(()) => Ok(temp),
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                Err(error)
            }
        }
    }

    fn commit(&self, path: &Path, temp: &Path) -> Result<()> {
        let backup = sibling_path(path, ".bak");
        let backup_temp = sibling_path(&backup, ".tmp");

        let result = (|| {
            if path.exists() {
                copy_file(path, &backup_temp)?;
                std::fs::rename(&backup_temp, &backup).with_context(|| {
                    format!("failed to replace the backup at {}", backup.display())
                })?;
            }
            std::fs::rename(temp, path)
                .with_context(|| format!("failed to move {} into place", temp.display()))
        })();

        if result.is_err() {
            let _ = std::fs::remove_file(temp);
            let _ = std::fs::remove_file(&backup_temp);
        }
        result
    }

    fn write_zip(&self, path: &Path) -> Result<()> {
        if self.source_prefix.is_empty() {
            return self.write_zip_body(path);
        }

        // A `.ezip` is an 8-byte header followed by a normal zip. Zip offsets
        // are relative to the start of the zip, so build the body separately
        // and prepend the header instead of seeking past it.
        let body = sibling_path(path, ".body");
        let result = self.write_zip_body(&body).and_then(|()| {
            let mut out = File::create(path)
                .with_context(|| format!("failed to create {}", path.display()))?;
            out.write_all(&self.source_prefix)?;
            let mut body_file =
                File::open(&body).with_context(|| format!("failed to open {}", body.display()))?;
            std::io::copy(&mut body_file, &mut out)
                .with_context(|| format!("failed to write {}", path.display()))?;
            out.sync_all()
                .with_context(|| format!("failed to flush {}", path.display()))?;
            Ok(())
        });
        let _ = std::fs::remove_file(&body);
        result
    }

    fn write_zip_body(&self, path: &Path) -> Result<()> {
        let file =
            File::create(path).with_context(|| format!("failed to create {}", path.display()))?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        // Preserve unknown entries byte for byte.
        for (name, bytes) in &self.extra_entries {
            write_raw_entry(&mut zip, name, bytes, options)?;
        }

        // Preserve modeled entries that failed to parse. Writing them raw also
        // means the typed sections below must not emit a second copy.
        for (name, bytes) in &self.unparsed_entries {
            write_raw_entry(&mut zip, name, bytes, options)?;
        }
        let unparsed = |name: &str| self.unparsed_entries.contains_key(name);

        if !unparsed("exportInfo")
            && let Some(info) = &self.export_info
        {
            zip.start_file("exportInfo", options)?;
            zip.write_all(serde_json::to_string(info)?.as_bytes())?;
        }
        if !unparsed("settings")
            && let Some(settings) = &self.settings
        {
            zip.start_file("settings", options)?;
            zip.write_all(serde_json::to_string(settings)?.as_bytes())?;
        }

        if !unparsed("stores/Subscriptions") {
            zip.start_file("stores/Subscriptions", options)?;
            zip.write_all(serde_json::to_string(&self.subscriptions)?.as_bytes())?;
        }

        if !unparsed("stores/Playlists") {
            zip.start_file("stores/Playlists", options)?;
            zip.write_all(serde_json::to_string(&self.playlists)?.as_bytes())?;
        }

        if !unparsed("stores/Watch_later") {
            zip.start_file("stores/Watch_later", options)?;
            zip.write_all(serde_json::to_string(&self.watch_later)?.as_bytes())?;
        }

        if !unparsed("stores/subscription_groups") {
            let mut groups: Vec<String> = self
                .subscription_groups
                .iter()
                .map(|g| serde_json::to_string(g).unwrap_or_else(|_| "{}".to_string()))
                .collect();
            groups.extend(self.unparsed_subscription_groups.iter().cloned());
            zip.start_file("stores/subscription_groups", options)?;
            zip.write_all(serde_json::to_string(&groups)?.as_bytes())?;
        }

        if !unparsed("stores/history") {
            let mut history: Vec<String> = self.history.iter().map(|h| h.to_raw()).collect();
            history.extend(self.unparsed_history.iter().cloned());
            zip.start_file("stores/history", options)?;
            zip.write_all(serde_json::to_string(&history)?.as_bytes())?;
        }

        if !unparsed("plugins") {
            zip.start_file("plugins", options)?;
            zip.write_all(serde_json::to_string(&self.plugins)?.as_bytes())?;
        }

        if !unparsed("plugin_settings") {
            zip.start_file("plugin_settings", options)?;
            zip.write_all(serde_json::to_string(&self.plugin_settings)?.as_bytes())?;
        }

        if !unparsed("cache_videos") {
            zip.start_file("cache_videos", options)?;
            zip.write_all(serde_json::to_string(&self.cache_videos)?.as_bytes())?;
        }

        if !unparsed("cache_channels") {
            zip.start_file("cache_channels", options)?;
            zip.write_all(serde_json::to_string(&self.cache_channels)?.as_bytes())?;
        }

        let file = zip.finish()?;
        file.sync_all()
            .with_context(|| format!("failed to flush {}", path.display()))?;
        Ok(())
    }

    /// Number of entries/rows that were kept verbatim because they failed to
    /// parse. Saves preserve them, but the UI asks for confirmation first.
    pub fn unparsed_count(&self) -> usize {
        self.unparsed_entries.len()
            + self.unparsed_history.len()
            + self.unparsed_subscription_groups.len()
    }

    pub fn ensure_settings(&mut self) -> &mut Settings {
        if self.settings.is_none() {
            self.settings = Some(Settings::default());
        }
        self.settings.as_mut().unwrap()
    }
}

/// Parse a modeled entry, or keep its original bytes when parsing fails.
///
/// Parsing is lossy only for entries that succeed; anything we cannot
/// understand is written back untouched on the next save.
fn parse_or_keep<T: DeserializeOwned>(
    name: &str,
    text: &str,
    bytes: &[u8],
    unparsed: &mut BTreeMap<String, Vec<u8>>,
    warnings: &mut Vec<String>,
) -> Option<T> {
    match serde_json::from_str(text) {
        Ok(value) => Some(value),
        Err(error) => {
            unparsed.insert(name.to_string(), bytes.to_vec());
            warnings.push(format!("{name}: kept as-is (parse error: {error})"));
            None
        }
    }
}

/// Write a preserved entry without interpreting it.
fn write_raw_entry(
    zip: &mut zip::ZipWriter<File>,
    name: &str,
    bytes: &[u8],
    options: zip::write::SimpleFileOptions,
) -> Result<()> {
    zip.start_file(name, options)?;
    zip.write_all(bytes)?;
    Ok(())
}

/// Magic bytes at the start of every Grayjay automatic backup.
const EZIP_MAGIC: [u8; 4] = [0x11, 0x22, 0x33, 0x44];
/// Marker that distinguishes the current `.ezip` header from legacy encrypted ones.
const EZIP_MARKER: &[u8; 2] = b"GJ";
/// Current `.ezip` format version.
const EZIP_VERSION: u8 = 1;
/// Header flag set when the automatic backup is encrypted.
const EZIP_FLAG_ENCRYPTED: u8 = 0x01;

/// Read the start of an archive and return the offset where the zip payload
/// begins, plus any `.ezip` header that should be preserved on save.
///
/// Plain `.zip` exports start with `PK` and have no prefix. Current `.ezip`
/// backups use an 8-byte header; legacy headers were encrypted and cannot be
/// opened without Grayjay's password handling.
fn ezip_header(file: &mut File) -> Result<(u64, Vec<u8>)> {
    let mut header = [0u8; 8];
    let read = file.read(&mut header)?;
    let header = &header[..read];

    if header.starts_with(b"PK") {
        return Ok((0, Vec::new()));
    }
    if header.len() >= 4 && &header[..4] == EZIP_MAGIC.as_slice() {
        if header.len() < 8 {
            bail!("truncated .ezip header");
        }
        if &header[4..6] != EZIP_MARKER.as_slice() {
            bail!(
                "legacy encrypted .ezip backups are not supported; export an unencrypted backup from Grayjay"
            );
        }
        let version = header[6];
        if version != EZIP_VERSION {
            bail!("unsupported .ezip format version {version}; expected {EZIP_VERSION}");
        }
        if header[7] & EZIP_FLAG_ENCRYPTED != 0 {
            bail!(
                "encrypted .ezip backups are not supported; export an unencrypted backup from Grayjay"
            );
        }
        return Ok((8, header.to_vec()));
    }

    bail!("not a Grayjay export zip or .ezip backup")
}

/// Sibling path with a suffix appended, e.g. `archive.zip` -> `archive.zip.tmp`.
fn sibling_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Copy `from` to `to` and flush the copy before it is used as a backup.
fn copy_file(from: &Path, to: &Path) -> Result<()> {
    std::fs::copy(from, to)
        .with_context(|| format!("failed to copy {} to {}", from.display(), to.display()))?;
    File::open(to)
        .and_then(|file| file.sync_all())
        .with_context(|| format!("failed to flush {}", to.display()))?;
    Ok(())
}

/// Parse a user-entered value for settings properties.
/// Tries JSON first; if that fails, treats input as a plain string.
pub fn parse_setting_value(input: &str) -> Value {
    let t = input.trim();
    if t.is_empty() {
        return Value::String(String::new());
    }
    serde_json::from_str(t).unwrap_or_else(|_| Value::String(input.to_string()))
}

/// Format a settings property value for display/editing.
pub fn format_setting_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        _ => serde_json::to_string(v).unwrap_or_else(|_| format!("{v:?}")),
    }
}

/// Parse plugin setting value: "null" => None, else Some(text).
pub fn parse_plugin_setting_value(input: &str) -> Option<String> {
    let t = input.trim();
    if t.eq_ignore_ascii_case("null") {
        None
    } else {
        Some(input.to_string())
    }
}

/// Format plugin setting value for display/editing.
pub fn format_plugin_setting_value(v: &Option<String>) -> String {
    match v {
        None => "null".to_string(),
        Some(s) => s.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Scratch directory cleaned up when the test ends.
    struct ScratchDir(PathBuf);

    impl ScratchDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("grayjay-export-tui-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_fixture(path: &Path, entries: &[(&str, Vec<u8>)]) {
        let file = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn read_entry(path: &Path, name: &str) -> Vec<u8> {
        let file = File::open(path).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        let mut entry = zip.by_name(name).unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        bytes
    }

    /// One archive containing every modeled entry, an unknown store and a
    /// non-UTF-8 blob.
    fn fixture_entries() -> Vec<(&'static str, Vec<u8>)> {
        let group = serde_json::json!({
            "id": "group-1",
            "name": "Favourites",
            "urls": ["https://youtube.com/@a"],
            "lastChange": 1_700_000_100_i64,
            "creationTime": 1_700_000_000_i64,
        });
        let history =
            serde_json::json!(["https://youtube.com/watch?v=one|||1700000000|||42|||First video"]);
        let settings = serde_json::json!({
            "didFirstStart": true,
            "advancedSettings": false,
            "tabs": [{"id": 1, "enabled": true}],
            "theme": "midnight",
        });
        let watch_later = serde_json::json!([{
            "name": "Later one",
            "url": "https://youtube.com/watch?v=later",
            "datetime": 1_700_000_200_i64,
        }]);
        let plugin_settings = serde_json::json!({
            "plugin-a": {"apiKey": "secret", "region": null}
        });
        let cache_videos = serde_json::json!([{
            "name": "Cached video",
            "url": "https://youtube.com/watch?v=cached",
            "datetime": 1_700_000_300_i64,
            "thumbnails": {"sources": [{"url": "https://img.example/1.jpg", "quality": 1}]},
        }]);
        let cache_channels = serde_json::json!([{
            "name": "Cached channel",
            "url": "https://youtube.com/@cached",
            "links": [],
            "urlAlternatives": ["https://youtube.com/c/cached"],
        }]);

        vec![
            ("exportInfo", br#"{"version":"1"}"#.to_vec()),
            ("settings", serde_json::to_vec(&settings).unwrap()),
            (
                "stores/Subscriptions",
                br#"["https://youtube.com/@a"]"#.to_vec(),
            ),
            ("stores/Playlists", br#"["PlaylistReconString"]"#.to_vec()),
            (
                "stores/Watch_later",
                serde_json::to_vec(&watch_later).unwrap(),
            ),
            (
                "stores/subscription_groups",
                serde_json::to_vec(&vec![serde_json::to_string(&group).unwrap()]).unwrap(),
            ),
            ("stores/history", serde_json::to_vec(&history).unwrap()),
            (
                "plugins",
                br#"{"plugin-a":"https://plugins.example/a.js"}"#.to_vec(),
            ),
            (
                "plugin_settings",
                serde_json::to_vec(&plugin_settings).unwrap(),
            ),
            ("cache_videos", serde_json::to_vec(&cache_videos).unwrap()),
            (
                "cache_channels",
                serde_json::to_vec(&cache_channels).unwrap(),
            ),
            (
                "stores/FutureStore",
                br#"["https://future.example"]"#.to_vec(),
            ),
            ("binary/blob", vec![0xff, 0x00, 0xfe, 0x80]),
        ]
    }

    fn loaded_fixture(dir: &ScratchDir) -> (PathBuf, ExportArchive) {
        let path = dir.file("export.zip");
        write_fixture(&path, &fixture_entries());
        let archive = ExportArchive::load(&path).unwrap();
        (path, archive)
    }

    fn zip_bytes(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (name, bytes) in entries {
                zip.start_file(*name, options).unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn ezip_bytes(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut bytes = [0x11, 0x22, 0x33, 0x44, b'G', b'J', 1, 0].to_vec();
        bytes.extend(zip_bytes(entries));
        bytes
    }

    #[test]
    fn loads_unencrypted_ezip_backups() {
        let dir = ScratchDir::new("loads-ezip");
        let path = dir.file("GrayjayBackup.ezip");
        std::fs::write(&path, ezip_bytes(&fixture_entries())).unwrap();

        let archive = ExportArchive::load(&path).unwrap();

        assert_eq!(archive.export_info.unwrap().version, "1");
        assert_eq!(archive.subscriptions, vec!["https://youtube.com/@a"]);
        assert_eq!(
            archive.source_prefix,
            [0x11, 0x22, 0x33, 0x44, b'G', b'J', 1, 0]
        );
    }

    #[test]
    fn save_preserves_the_ezip_header() {
        let dir = ScratchDir::new("save-keeps-ezip");
        let path = dir.file("GrayjayBackup.ezip");
        std::fs::write(&path, ezip_bytes(&fixture_entries())).unwrap();
        let archive = ExportArchive::load(&path).unwrap();

        archive.save(&path).unwrap();

        let saved = std::fs::read(&path).unwrap();
        assert_eq!(
            &saved[..8],
            [0x11, 0x22, 0x33, 0x44, b'G', b'J', 1, 0],
            "the auto-backup header must survive a save"
        );
        assert_eq!(
            ExportArchive::load(&path).unwrap().subscriptions,
            vec!["https://youtube.com/@a"]
        );
        assert!(!dir.file("GrayjayBackup.ezip.tmp.body").exists());
    }

    #[test]
    fn refuses_encrypted_ezip_backups() {
        let dir = ScratchDir::new("refuses-encrypted-ezip");
        let path = dir.file("encrypted.ezip");
        std::fs::write(&path, [0x11, 0x22, 0x33, 0x44, b'G', b'J', 1, 0x01]).unwrap();

        let error = ExportArchive::load(&path).unwrap_err();
        let message = format!("{error:#}");

        assert!(
            message.contains("encrypted .ezip"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn refuses_unsupported_ezip_versions_and_legacy_headers() {
        let dir = ScratchDir::new("refuses-bad-ezip");
        let versioned = dir.file("future.ezip");
        std::fs::write(&versioned, [0x11, 0x22, 0x33, 0x44, b'G', b'J', 2, 0x00]).unwrap();
        let error = format!("{:#}", ExportArchive::load(&versioned).unwrap_err());
        assert!(error.contains("version 2"), "unexpected error: {error}");

        let legacy = dir.file("legacy.ezip");
        std::fs::write(&legacy, [0x11, 0x22, 0x33, 0x44, 1, 0, 0, 0]).unwrap();
        let error = format!("{:#}", ExportArchive::load(&legacy).unwrap_err());
        assert!(
            error.contains("legacy encrypted"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn loads_every_modeled_collection() {
        let dir = ScratchDir::new("loads-every-modeled-collection");
        let (_, archive) = loaded_fixture(&dir);

        assert_eq!(archive.export_info.unwrap().version, "1");
        assert_eq!(archive.subscriptions, vec!["https://youtube.com/@a"]);
        assert_eq!(archive.playlists, vec!["PlaylistReconString"]);
        assert_eq!(archive.watch_later.len(), 1);
        assert_eq!(archive.watch_later[0]["name"], "Later one");
        assert_eq!(archive.subscription_groups.len(), 1);
        assert_eq!(archive.subscription_groups[0].name, "Favourites");
        assert_eq!(archive.history.len(), 1);
        assert_eq!(archive.history[0].title, "First video");
        assert_eq!(archive.plugins.len(), 1);
        assert_eq!(
            archive.plugin_settings["plugin-a"]["apiKey"].as_deref(),
            Some("secret")
        );
        assert_eq!(archive.plugin_settings["plugin-a"]["region"], None);
        assert_eq!(archive.cache_videos.len(), 1);
        assert_eq!(
            archive.cache_videos[0].name.as_deref(),
            Some("Cached video")
        );
        assert_eq!(archive.cache_channels.len(), 1);
        assert_eq!(
            archive.cache_channels[0].name.as_deref(),
            Some("Cached channel")
        );
    }

    #[test]
    fn save_round_trips_every_modeled_collection() {
        let dir = ScratchDir::new("save-round-trips");
        let (path, archive) = loaded_fixture(&dir);
        let settings_before = archive.settings.as_ref().unwrap().to_property_map();

        archive.save(&path).unwrap();
        let reloaded = ExportArchive::load(&path).unwrap();

        assert_eq!(reloaded.export_info.unwrap().version, "1");
        assert_eq!(
            reloaded.settings.as_ref().unwrap().to_property_map(),
            settings_before
        );
        assert_eq!(reloaded.subscriptions, archive.subscriptions);
        assert_eq!(reloaded.playlists, archive.playlists);
        assert_eq!(reloaded.watch_later, archive.watch_later);
        assert_eq!(reloaded.subscription_groups[0].id, "group-1");
        assert_eq!(
            reloaded.subscription_groups[0].urls,
            vec!["https://youtube.com/@a"]
        );
        assert_eq!(reloaded.history[0].url, "https://youtube.com/watch?v=one");
        assert_eq!(reloaded.history[0].position, 42);
        assert_eq!(reloaded.plugins, archive.plugins);
        assert_eq!(reloaded.plugin_settings, archive.plugin_settings);
        assert_eq!(reloaded.cache_videos[0].url, archive.cache_videos[0].url);
        assert_eq!(
            reloaded.cache_videos[0].thumbnails.sources.len(),
            1,
            "thumbnail cache survives the round trip"
        );
        assert_eq!(
            reloaded.cache_channels[0].url_alternatives,
            vec!["https://youtube.com/c/cached"]
        );
    }

    #[test]
    fn save_preserves_unknown_entries_byte_for_byte() {
        let dir = ScratchDir::new("save-preserves-unknown");
        let (path, archive) = loaded_fixture(&dir);
        assert_eq!(
            archive.extra_entries["stores/FutureStore"],
            br#"["https://future.example"]"#
        );

        archive.save(&path).unwrap();

        assert_eq!(
            read_entry(&path, "stores/FutureStore"),
            br#"["https://future.example"]"#
        );
        assert_eq!(
            read_entry(&path, "binary/blob"),
            vec![0xff, 0x00, 0xfe, 0x80],
            "non-UTF-8 entries are stored and written back unchanged"
        );
    }

    #[test]
    fn save_writes_the_grayjay_entry_names() {
        let dir = ScratchDir::new("save-writes-entry-names");
        let (path, archive) = loaded_fixture(&dir);

        archive.save(&path).unwrap();

        let file = File::open(&path).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        for name in [
            "exportInfo",
            "settings",
            "stores/Subscriptions",
            "stores/Playlists",
            "stores/Watch_later",
            "stores/subscription_groups",
            "stores/history",
            "plugins",
            "plugin_settings",
            "cache_videos",
            "cache_channels",
        ] {
            assert!(zip.by_name(name).is_ok(), "missing {name}");
        }
    }

    #[test]
    fn save_keeps_the_previous_archive_as_backup() {
        let dir = ScratchDir::new("save-keeps-backup");
        let path = dir.file("export.zip");
        write_fixture(&path, &fixture_entries());
        let mut archive = ExportArchive::load(&path).unwrap();

        archive
            .subscriptions
            .push("https://youtube.com/@second".to_string());
        archive.save(&path).unwrap();

        assert_eq!(ExportArchive::load(&path).unwrap().subscriptions.len(), 2);
        let backup = ExportArchive::load(dir.file("export.zip.bak")).unwrap();
        assert_eq!(backup.subscriptions, vec!["https://youtube.com/@a"]);
        assert!(!dir.file("export.zip.tmp").exists());
        assert!(!dir.file("export.zip.bak.tmp").exists());

        // A second save rotates the backup instead of failing on it.
        archive
            .subscriptions
            .push("https://youtube.com/@third".to_string());
        archive.save(&path).unwrap();

        assert_eq!(ExportArchive::load(&path).unwrap().subscriptions.len(), 3);
        assert_eq!(
            ExportArchive::load(dir.file("export.zip.bak"))
                .unwrap()
                .subscriptions
                .len(),
            2
        );
    }

    #[test]
    fn a_failed_save_leaves_the_original_untouched() {
        let dir = ScratchDir::new("failed-save-leaves-original");
        let path = dir.file("export.zip");
        write_fixture(&path, &fixture_entries());
        let original = std::fs::read(&path).unwrap();
        let archive = ExportArchive::load(&path).unwrap();

        // A directory at the staging path makes the write fail before the
        // destination is touched.
        std::fs::create_dir(dir.file("export.zip.tmp")).unwrap();

        let error = archive.save(&path).unwrap_err();
        assert!(
            format!("{error:#}").contains("export.zip.tmp"),
            "unexpected error: {error:#}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert!(!dir.file("export.zip.bak").exists());
    }

    #[test]
    fn saving_a_new_path_does_not_create_a_backup() {
        let dir = ScratchDir::new("save-new-path");
        let path = dir.file("fresh.zip");

        ExportArchive::default().save(&path).unwrap();

        assert!(path.exists());
        assert!(!dir.file("fresh.zip.bak").exists());
        assert!(ExportArchive::load(&path).is_ok());
    }

    #[test]
    fn checked_save_writes_when_the_file_is_unchanged() {
        let dir = ScratchDir::new("checked-save-unchanged");
        let path = dir.file("export.zip");
        write_fixture(&path, &fixture_entries());
        let mut archive = ExportArchive::load(&path).unwrap();
        let stamp = DiskState::capture(&path).unwrap();

        archive
            .subscriptions
            .push("https://youtube.com/@second".to_string());
        let outcome = archive.save_checked(&path, &stamp).unwrap();

        assert_eq!(outcome, SaveOutcome::Saved);
        assert_eq!(ExportArchive::load(&path).unwrap().subscriptions.len(), 2);
        assert!(!dir.file("export.zip.tmp").exists());
    }

    #[test]
    fn checked_save_refuses_an_in_place_change() {
        let dir = ScratchDir::new("checked-save-in-place");
        let path = dir.file("export.zip");
        write_fixture(&path, &fixture_entries());
        let archive = ExportArchive::load(&path).unwrap();
        let stamp = DiskState::capture(&path).unwrap();

        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(b"external edit").unwrap();
        drop(file);
        let external = std::fs::read(&path).unwrap();

        let outcome = archive.save_checked(&path, &stamp).unwrap();

        assert_eq!(outcome, SaveOutcome::ChangedOnDisk);
        assert_eq!(std::fs::read(&path).unwrap(), external);
        assert!(!dir.file("export.zip.bak").exists());
        assert!(!dir.file("export.zip.tmp").exists());
    }

    #[test]
    fn checked_save_refuses_a_replaced_archive() {
        let dir = ScratchDir::new("checked-save-replaced");
        let path = dir.file("export.zip");
        write_fixture(&path, &fixture_entries());
        let archive = ExportArchive::load(&path).unwrap();
        let stamp = DiskState::capture(&path).unwrap();

        let replacement = dir.file("replacement.zip");
        ExportArchive::default().save(&replacement).unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        let external = std::fs::read(&path).unwrap();

        let outcome = archive.save_checked(&path, &stamp).unwrap();

        assert_eq!(outcome, SaveOutcome::ChangedOnDisk);
        assert_eq!(std::fs::read(&path).unwrap(), external);
    }

    #[test]
    fn checked_save_refuses_a_missing_archive() {
        let dir = ScratchDir::new("checked-save-missing");
        let path = dir.file("export.zip");
        write_fixture(&path, &fixture_entries());
        let archive = ExportArchive::load(&path).unwrap();
        let stamp = DiskState::capture(&path).unwrap();

        std::fs::remove_file(&path).unwrap();
        let outcome = archive.save_checked(&path, &stamp).unwrap();

        assert_eq!(outcome, SaveOutcome::ChangedOnDisk);
        assert!(!path.exists());
    }

    #[test]
    fn disk_state_reports_inspection_errors() {
        let dir = ScratchDir::new("disk-state-error");
        let blocker = dir.file("blocker");
        std::fs::write(&blocker, b"not a directory").unwrap();

        let error = DiskState::capture(&dir.file("blocker/child.zip")).unwrap_err();

        assert!(
            format!("{error:#}").contains("failed to inspect"),
            "unexpected error: {error:#}"
        );
    }

    #[test]
    fn history_recon_string_round_trips() {
        let entry = HistoryEntry {
            url: "https://youtube.com/watch?v=one".to_string(),
            datetime: 1_700_000_000,
            position: 42,
            title: "First video".to_string(),
        };

        assert_eq!(HistoryEntry::parse(&entry.to_raw()), Some(entry));
    }

    #[test]
    fn history_parse_rejects_incomplete_rows() {
        assert_eq!(HistoryEntry::parse("https://example"), None);
        assert_eq!(
            HistoryEntry::parse("https://example|||not-a-date|||1|||x"),
            None
        );
    }

    /// One malformed whole entry, one malformed whole store, and one bad row
    /// in each of the two reconstruction-style stores.
    fn malformed_entries() -> Vec<(&'static str, Vec<u8>)> {
        let group = serde_json::json!({
            "id": "group-ok",
            "name": "Okay",
            "urls": [],
            "lastChange": 0,
            "creationTime": 0,
        });
        vec![
            ("settings", br#"{"didFirstStart": tru"#.to_vec()),
            (
                "stores/Subscriptions",
                br#"["https://example.com/unterminated"#.to_vec(),
            ),
            (
                "stores/history",
                serde_json::to_vec(&vec![
                    "https://youtube.com/watch?v=ok|||1700000000|||1|||Fine".to_string(),
                    "https://youtube.com/watch?v=bad|||not-a-date|||1|||Broken".to_string(),
                ])
                .unwrap(),
            ),
            (
                "stores/subscription_groups",
                serde_json::to_vec(&vec![
                    serde_json::to_string(&group).unwrap(),
                    "not-json".to_string(),
                ])
                .unwrap(),
            ),
        ]
    }

    #[test]
    fn load_reports_unparsed_entries_without_dropping_them() {
        let dir = ScratchDir::new("load-unparsed");
        let path = dir.file("export.zip");
        write_fixture(&path, &malformed_entries());

        let archive = ExportArchive::load(&path).unwrap();

        assert_eq!(archive.unparsed_count(), 4);
        assert!(archive.unparsed_entries.contains_key("settings"));
        assert!(
            archive
                .unparsed_entries
                .contains_key("stores/Subscriptions")
        );
        assert!(archive.settings.is_none());
        assert!(archive.subscriptions.is_empty());
        assert_eq!(archive.history.len(), 1);
        assert_eq!(archive.unparsed_history.len(), 1);
        assert_eq!(archive.subscription_groups.len(), 1);
        assert_eq!(archive.unparsed_subscription_groups.len(), 1);
        assert!(
            archive
                .load_warnings
                .iter()
                .any(|warning| warning.contains("settings")),
            "warnings: {:?}",
            archive.load_warnings
        );
    }

    #[test]
    fn save_preserves_unparsed_entries_and_rows_verbatim() {
        let dir = ScratchDir::new("save-preserves-unparsed");
        let path = dir.file("export.zip");
        write_fixture(&path, &malformed_entries());
        let archive = ExportArchive::load(&path).unwrap();

        archive.save(&path).unwrap();

        assert_eq!(read_entry(&path, "settings"), br#"{"didFirstStart": tru"#);
        assert_eq!(
            read_entry(&path, "stores/Subscriptions"),
            br#"["https://example.com/unterminated"#
        );

        let history: Vec<String> =
            serde_json::from_slice(&read_entry(&path, "stores/history")).unwrap();
        assert!(
            history
                .iter()
                .any(|row| row == "https://youtube.com/watch?v=bad|||not-a-date|||1|||Broken")
        );

        let groups: Vec<String> =
            serde_json::from_slice(&read_entry(&path, "stores/subscription_groups")).unwrap();
        assert!(groups.iter().any(|group| group == "not-json"));

        let reloaded = ExportArchive::load(&path).unwrap();
        assert_eq!(reloaded.unparsed_count(), 4);
        assert!(reloaded.unparsed_entries.contains_key("settings"));
        assert_eq!(reloaded.history.len(), 1);
        assert_eq!(reloaded.unparsed_history.len(), 1);
    }
}
