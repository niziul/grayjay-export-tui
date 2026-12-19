# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- A themed startup menu that prompts for an archive path when no
  `export_*.zip` is found in the current directory. It supports path
  completion and retries after a missing file, explains when no export was found, uses `o` to open and `q`/`Esc`/`Ctrl-C` to quit, keeps the explicit-path error for non-interactive launches, and shows the build version in the menu title.
- `Ctrl-P` opens a searchable command palette from any mode, and `:` opens it
  from Normal mode. It fuzzy-matches available commands and runs them through
  the same handlers as their keybindings.
- Same-path saves detect an archive that changed on disk since it was loaded or
  last saved, and offer overwrite, reload, or keep editing instead of silently
  replacing the other program's changes.
- Mouse-wheel scrolling for list/detail panes and scrollable modals; bracketed
  paste for text editors, filters, and path prompts with control-character
  filtering.
- Saves are atomic and keep the previous archive as `<name>.bak`.
- The status bar and Overview report archive entries that could not be parsed;
  `Ctrl-S` confirms a save while they are present.
- Quitting and reloading ask for confirmation when there are unsaved changes.
- Unencrypted `.ezip` auto-backups open directly, and saving one preserves its
  header. Encrypted and legacy backups are rejected with a clear error.
- `/` filters the current tab incrementally; each tab keeps its own query and
  the list title shows `matching/total`.
- `u` undoes the last 20 archive changes, including deletes. Saving or reloading
  clears the undo history.
- `o` cycles archive / ascending / descending order per tab, and `d` removes
  duplicate URLs from Subscriptions, Groups, or History after confirmation
  (undoable).
- `p` on History opens a prune menu: delete entries older than N days or keep
  only the newest N. The confirmation shows how many entries will go, and `u`
  undoes it.
- `m` merges subscriptions, playlists, and subscription groups from another
  `.zip`/`.ezip` export, skipping URLs and playlists already present. Groups
  match by id (or name when the id is empty), and the merge is undoable.
- `R` rebuilds the video and channel caches, dropping cached entries that no
  history row, playlist URL, subscription, or group URL references anymore
  (undoable).
- `S` saves to a new path (with `~` expansion), leaves the original file
  untouched, and keeps editing the new file.
- Omitting the archive path opens the newest `export_*.zip` in the current
  directory, ranked by the timestamp in its name. An explicit path is never
  replaced by a fallback, and `.ezip` backups must be passed explicitly.
- `-V` includes the short build Git SHA, or `unknown` outside a Git checkout.
- The footer advertises only the actions valid for the current section and
  modal, and empty lists explain what the section holds and what to do next.
  A filtered-to-zero list says so instead of looking genuinely empty.

### Changed

- README: add a quick start with Cargo Git install, promote the mise workflow,
  and clarify current startup, save, keybinding, and theme behavior.
- Panic reports now come from color-eyre alone; the release-only human-panic
  dump file was removed.
- Internal: the Explorer is split into focused modules; no behavior,
  keybinding, or archive-format changes.
- README screenshots and the hero GIF are generated from a synthetic archive
  with `mise run screenshots` and `mise run demo` instead of being captured
  manually.

### Fixed

- Archive entries and history rows that fail to parse are preserved verbatim
  instead of being silently dropped on load and save.

## [0.1.0] - 2026-12-09

### Added

- Tabbed browser for Grayjay export archives: overview, settings, subscriptions,
  groups, history, playlists, plugins, videos, and channels.
- Add, edit, and delete support for every collection, including group URLs and
  shared property editors for archive and plugin settings.
- Four built-in themes plus Omarchy palettes, switchable live.
- Configurable keybindings and styles through JSON, JSON5, YAML, TOML, or INI.
