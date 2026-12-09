use color_eyre::eyre::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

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

impl ExportArchive {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();
        let file =
            File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
        let mut zip = zip::ZipArchive::new(file).context("failed to read zip archive")?;

        let mut archive = ExportArchive::default();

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

            match name.as_str() {
                "exportInfo" => archive.export_info = serde_json::from_str(&buf).ok(),
                "settings" => archive.settings = serde_json::from_str(&buf).ok(),
                "stores/Subscriptions" => {
                    archive.subscriptions = serde_json::from_str(&buf).unwrap_or_default()
                }
                "stores/Playlists" => {
                    archive.playlists = serde_json::from_str(&buf).unwrap_or_default()
                }
                "stores/Watch_later" => {
                    archive.watch_later = serde_json::from_str(&buf).unwrap_or_default()
                }
                "stores/subscription_groups" => {
                    let raw: Vec<String> = serde_json::from_str(&buf).unwrap_or_default();
                    archive.subscription_groups = raw
                        .iter()
                        .filter_map(|s| serde_json::from_str(s).ok())
                        .collect();
                }
                "stores/history" => {
                    let raw: Vec<String> = serde_json::from_str(&buf).unwrap_or_default();
                    archive.history = raw.iter().filter_map(|s| HistoryEntry::parse(s)).collect();
                }
                "plugins" => archive.plugins = serde_json::from_str(&buf).unwrap_or_default(),
                "plugin_settings" => {
                    archive.plugin_settings = serde_json::from_str(&buf).unwrap_or_default()
                }
                "cache_videos" => {
                    archive.cache_videos = serde_json::from_str(&buf).unwrap_or_default()
                }
                "cache_channels" => {
                    archive.cache_channels = serde_json::from_str(&buf).unwrap_or_default()
                }
                _ => {
                    archive.extra_entries.insert(name, bytes);
                }
            }
        }

        Ok(archive)
    }

    pub fn save<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let path = path.as_ref();
        let file =
            File::create(path).with_context(|| format!("failed to create {}", path.display()))?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        // Preserve unknown entries
        for (name, bytes) in &self.extra_entries {
            zip.start_file(name, options)?;
            zip.write_all(bytes)?;
        }

        if let Some(info) = &self.export_info {
            zip.start_file("exportInfo", options)?;
            zip.write_all(serde_json::to_string(info)?.as_bytes())?;
        }
        if let Some(settings) = &self.settings {
            zip.start_file("settings", options)?;
            zip.write_all(serde_json::to_string(settings)?.as_bytes())?;
        }

        zip.start_file("stores/Subscriptions", options)?;
        zip.write_all(serde_json::to_string(&self.subscriptions)?.as_bytes())?;

        zip.start_file("stores/Playlists", options)?;
        zip.write_all(serde_json::to_string(&self.playlists)?.as_bytes())?;

        zip.start_file("stores/Watch_later", options)?;
        zip.write_all(serde_json::to_string(&self.watch_later)?.as_bytes())?;

        let groups: Vec<String> = self
            .subscription_groups
            .iter()
            .map(|g| serde_json::to_string(g).unwrap_or_else(|_| "{}".to_string()))
            .collect();
        zip.start_file("stores/subscription_groups", options)?;
        zip.write_all(serde_json::to_string(&groups)?.as_bytes())?;

        let history: Vec<String> = self.history.iter().map(|h| h.to_raw()).collect();
        zip.start_file("stores/history", options)?;
        zip.write_all(serde_json::to_string(&history)?.as_bytes())?;

        zip.start_file("plugins", options)?;
        zip.write_all(serde_json::to_string(&self.plugins)?.as_bytes())?;

        zip.start_file("plugin_settings", options)?;
        zip.write_all(serde_json::to_string(&self.plugin_settings)?.as_bytes())?;

        zip.start_file("cache_videos", options)?;
        zip.write_all(serde_json::to_string(&self.cache_videos)?.as_bytes())?;

        zip.start_file("cache_channels", options)?;
        zip.write_all(serde_json::to_string(&self.cache_channels)?.as_bytes())?;

        zip.finish()?;
        Ok(())
    }

    pub fn ensure_settings(&mut self) -> &mut Settings {
        if self.settings.is_none() {
            self.settings = Some(Settings::default());
        }
        self.settings.as_mut().unwrap()
    }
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
