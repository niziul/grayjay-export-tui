use super::*;

pub(super) fn scroll_offset(offset: u16, down: bool, amount: u16) -> u16 {
    if down {
        offset.saturating_add(amount)
    } else {
        offset.saturating_sub(amount)
    }
}

/// Paste only printable text, preserving line breaks only in multiline fields.
/// CRLF and lone CR are normalized; tabs become two spaces in multiline input.
pub(super) fn sanitize_paste(
    text: &str,
    multiline: bool,
    flatten_newlines: bool,
) -> Option<String> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if !multiline && !flatten_newlines && normalized.contains('\n') {
        return None;
    }
    let mut output = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            '\n' if flatten_newlines => output.push(' '),
            '\n' if multiline => output.push('\n'),
            '\t' if multiline => output.push_str("  "),
            c if c.is_control() => {}
            c => output.push(c),
        }
    }
    Some(output)
}

pub(super) fn video_is_referenced(video: &CachedVideo, referenced: &HashSet<String>) -> bool {
    [video.url.as_deref(), video.share_url.as_deref()]
        .into_iter()
        .flatten()
        .any(|url| referenced.contains(url.trim()))
}

pub(super) fn channel_is_referenced(channel: &CachedChannel, referenced: &HashSet<String>) -> bool {
    channel
        .url
        .as_deref()
        .is_some_and(|url| referenced.contains(url.trim()))
        || channel
            .url_alternatives
            .iter()
            .any(|alt| referenced.contains(alt.trim()))
}

pub(super) fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(home) = std::env::var_os("HOME") {
        if trimmed == "~" {
            return PathBuf::from(home);
        }
        if let Some(rest) = trimmed.strip_prefix("~/") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(trimmed)
}

pub(super) fn group_merge_key(group: &SubscriptionGroup) -> String {
    if group.id.trim().is_empty() {
        format!("name:{}", group.name.trim().to_lowercase())
    } else {
        format!("id:{}", group.id.trim())
    }
}

pub(super) fn merge_string_list(
    target: &mut Vec<String>,
    seen: &mut HashSet<String>,
    source: &[String],
) -> usize {
    let mut added = 0;
    for item in source {
        let value = item.trim();
        if !value.is_empty() && seen.insert(value.to_string()) {
            target.push(value.to_string());
            added += 1;
        }
    }
    added
}

/// Merge subscriptions, playlists, and subscription groups, skipping entries
/// the target already has.
pub(super) fn merge_archive(
    target: &ExportArchive,
    source: &ExportArchive,
) -> (ExportArchive, MergeReport) {
    let mut merged = target.clone();
    let mut report = MergeReport::default();

    let mut seen_subscriptions: HashSet<String> = merged
        .subscriptions
        .iter()
        .map(|url| url.trim().to_string())
        .collect();
    report.subscriptions = merge_string_list(
        &mut merged.subscriptions,
        &mut seen_subscriptions,
        &source.subscriptions,
    );

    let mut seen_playlists: HashSet<String> = merged
        .playlists
        .iter()
        .map(|playlist| playlist.trim().to_string())
        .collect();
    report.playlists = merge_string_list(
        &mut merged.playlists,
        &mut seen_playlists,
        &source.playlists,
    );

    let mut indices: std::collections::HashMap<String, usize> = merged
        .subscription_groups
        .iter()
        .enumerate()
        .map(|(index, group)| (group_merge_key(group), index))
        .collect();
    let now = now_unix();
    for group in &source.subscription_groups {
        let key = group_merge_key(group);
        if let Some(&index) = indices.get(&key) {
            let existing = &mut merged.subscription_groups[index];
            let mut seen: HashSet<String> = existing
                .urls
                .iter()
                .map(|url| url.trim().to_string())
                .collect();
            let added = merge_string_list(&mut existing.urls, &mut seen, &group.urls);
            if added > 0 {
                existing.last_change = now;
                report.updated_groups += 1;
                report.group_urls += added;
            }
        } else {
            let mut incoming = group.clone();
            let mut seen = HashSet::new();
            incoming.urls.retain(|url| {
                let value = url.trim();
                !value.is_empty() && seen.insert(value.to_string())
            });
            indices.insert(key, merged.subscription_groups.len());
            report.new_groups += 1;
            report.group_urls += incoming.urls.len();
            merged.subscription_groups.push(incoming);
        }
    }

    (merged, report)
}

pub(super) fn duplicate_strings(items: &[String]) -> usize {
    let mut seen = HashSet::new();
    items
        .iter()
        .filter(|item| !seen.insert(item.trim().to_string()))
        .count()
}

pub(super) fn dedupe_strings(items: &mut Vec<String>) -> usize {
    let before = items.len();
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.trim().to_string()));
    before - items.len()
}

pub(super) fn duplicate_history_urls(items: &[HistoryEntry]) -> usize {
    let mut seen = HashSet::new();
    items
        .iter()
        .filter(|entry| !seen.insert(entry.url.trim().to_string()))
        .count()
}

pub(super) fn dedupe_history(items: &mut Vec<HistoryEntry>) -> usize {
    let before = items.len();
    let mut seen = HashSet::new();
    items.retain(|entry| seen.insert(entry.url.trim().to_string()));
    before - items.len()
}

pub(super) fn truncate(s: &str, max: usize) -> String {
    let s = s.replace('\n', " ");
    let count = s.chars().count();
    if count <= max {
        return s;
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub(super) fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

pub(super) fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(super) fn new_group_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("group-{nanos:x}-{:x}", std::process::id())
}

pub(super) fn summarize_image(image: &Option<Value>) -> String {
    match image {
        None => "none".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::Object(map)) => {
            if let Some(preset) = map.get("presetName").and_then(|v| v.as_str()) {
                format!("preset: {preset}")
            } else if let Some(url) = map.get("url").and_then(|v| v.as_str()) {
                format!("url: {}", truncate(url, 40))
            } else if let Some(sub) = map.get("subscriptionUrl").and_then(|v| v.as_str()) {
                format!("subscriptionUrl: {}", truncate(sub, 36))
            } else {
                format!("object ({} keys)", map.len())
            }
        }
        Some(v) => truncate(&v.to_string(), 50),
    }
}
