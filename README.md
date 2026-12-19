# Grayjay Export TUI

A terminal UI for viewing and editing [Grayjay](https://grayjay.app) export
archives: subscriptions, subscription groups, history, playlists, plugins,
videos, channels, and plugin/archive settings.

![Grayjay Export TUI demo](docs/demo.gif)

Written in Rust with [ratatui](https://ratatui.rs), it loads the export zip up
front, edits it in memory, and writes it back in place.

## Quick start

Requires a recent Rust toolchain (edition 2024 and let-chains; CI uses nightly).

Install the current Git version with Cargo:

```sh
cargo install --git https://github.com/niziul/grayjay-export-tui --locked
grayjay-export-tui path/to/export.zip
```

Or build from a checkout:

```sh
cargo build --release
./target/release/grayjay-export-tui path/to/export.zip
```

With no path, the app opens the newest `export_*.zip` in the current directory.
If there is no match, an interactive launch shows a welcome menu where `o`
opens a path and `q`/`Esc`/`Ctrl-C` quits. In scripts and CI, where a menu is not
possible, it prints an error explaining how to pass a path. Automatic
discovery never opens `.ezip` backups; pass one explicitly.

## Features

- Browse every collection in the export from a tabbed interface.
- Add, edit, and delete subscriptions, playlists, history entries, plugins,
  videos, channels, and subscription groups (including their URLs).
- Edit archive settings and per-plugin settings in a shared property editor.
- Four built-in themes plus Omarchy palettes, with live switching.
- Keybindings and styles configurable through JSON, JSON5, YAML, TOML, or INI.
- Keyboard-first: every action has a key, and `?` lists them. Mouse-wheel
  scrolling and bracketed paste are also supported.

## Screenshots

![Overview](docs/screenshots/overview.svg)

| | |
|:--:|:--:|
| **Settings**<br>![Settings](docs/screenshots/settings.svg) | **Subscriptions**<br>![Subscriptions](docs/screenshots/subscriptions.svg) |
| **Groups**<br>![Groups](docs/screenshots/groups.svg) | **History**<br>![History](docs/screenshots/history.svg) |
| **Playlists**<br>![Playlists](docs/screenshots/playlists.svg) | **Plugins**<br>![Plugins](docs/screenshots/plugins.svg) |
| **Videos**<br>![Videos](docs/screenshots/videos.svg) | **Channels**<br>![Channels](docs/screenshots/channels.svg) |

The screenshots and demo GIF are generated from a synthetic archive, so neither
contains personal export data. See [Development](#development) for regeneration
commands.

## Usage

### Starting the app

```sh
grayjay-export-tui [PATH] [-t TICK_RATE] [-F FRAME_RATE]
```

| Argument | Description |
| --- | --- |
| `PATH` | Path to the export zip or an unencrypted `.ezip` auto-backup. When omitted, the newest `export_*.zip` in the current directory is opened. |
| `-t`, `--tick-rate <FLOAT>` | Event tick rate in ticks per second. Default `4.0`. |
| `-F`, `--frame-rate <FLOAT>` | Render frame rate in frames per second. Default `30.0`. |
| `-h`, `--help` | Print help. |
| `-V`, `--version` | Print version, author, and config/data paths. |

`-V` also prints where configuration and data are read from, which is useful
when a setting seems to be ignored, and the short build Git SHA (`unknown`
outside a Git checkout).

Startup follows these rules:

- An explicit `PATH` is always used as given. A missing or invalid file is an
  error, not a reason to fall back to another archive.
- Without `PATH`, files named `export_*.zip` are ranked by a parsed
  `export_YYYY-MM-DD_HHMM[SS]` timestamp. Files without a parseable timestamp
  rank below timestamped files and are compared by modification time.
- `.ezip` backups must be passed explicitly. An unencrypted backup opens
  normally and keeps its 8-byte header when saved. Encrypted backups, legacy
  encrypted headers, and unsupported `.ezip` versions are rejected with an
  explanation instead of being parsed as garbage.

### Saving

`s` writes the archive back to the path it was opened from. The write is atomic:
the new archive is staged in a `.tmp` file and swapped in, and the previous
archive is kept next to it as `.bak`. A failed write leaves the original file
untouched. `r` reloads from disk and discards unsaved edits; `S` writes to a new
path and keeps editing that file. Quitting and reloading both ask for
confirmation when there are unsaved changes.

The app remembers the opened file's identity (size, modification time, and, on
Unix, device, inode, and change time). Before writing to the same path, it
checks whether that file changed on disk and, if so, offers `y` to overwrite,
`r` to reload, or `n`/`Esc` to keep editing without writing. The check is
repeated immediately before the swap, so a file that changes while the new
archive is being staged still prompts instead of being overwritten. `S` to a
different path is never blocked; `S` back to the current path uses the same
guard.

Entries and history rows that cannot be parsed are kept byte-for-byte instead of
being dropped. The status bar and Overview report how many were skipped, and
`Ctrl-S` confirms a save while they are present; the skipped data is still
written back verbatim.

## Keybindings

Default Normal-mode keybindings:

| Key | Action |
| --- | --- |
| `h` / `l`, `←` / `→`, `Tab` / `Shift-Tab` | Switch section |
| `j` / `k` | Move selection |
| `↑` / `↓` | Scroll the detail pane |
| `PageUp` / `PageDown` | Move selection by 10 |
| `g` / `G`, `Home` / `End` | Jump to first / last item |
| Mouse wheel | Scroll the pane under the pointer; over lists, move selection |
| `/` | Incremental filter on the current tab (`Esc` clears, `Enter` keeps it) |
| `a` | Add an item to the current collection |
| `e` / `Enter` | Edit the selected item (open the group editor on Groups) |
| `x` / `Delete` | Delete the selected item |
| `u` | Undo the last change (last 20 edits; cleared by save or reload) |
| `o` | Cycle the current tab's sort order: archive, ascending, descending |
| `d` | Remove duplicate URLs on Subscriptions, Groups, or History (asks first) |
| `m` | Merge subscriptions, playlists, and groups from another export |
| `R` | Rebuild the video/channel caches, dropping entries nothing references |
| `s` / `Ctrl-S` / `r` | Save / save despite unparsed data / reload from disk |
| `S` | Save as: write to a new path and keep editing that file |
| `p` | Edit plugin settings (Plugins) or open the prune menu (History) |
| `c` | Config menu (theme, settings editors, paths) |
| `t` | Cycle color theme |
| `Ctrl-P` / `:` | Search and run commands valid for the current section or modal |
| `?` / `F1` | Help |
| `q` / `Ctrl-C` / `Ctrl-D` | Quit (confirms unsaved changes) |
| `Ctrl-Z` | Suspend |

Sections: Overview, Settings, Subscriptions, Groups, History, Playlists,
Plugins, Videos, Channels. The welcome menu uses `o`/`O` to open a path and
`q`/`Q`/`Esc`/`Ctrl-C` to quit.

The footer shows only the keys that apply to the current section and modal, so
it is a safe reference while learning the UI. An empty section explains what it
holds and the next useful action; if a filter hides every row, the list says so
and points to `/` and `Esc` instead of looking empty.

The command palette works in every mode; `:` opens it from Normal mode and
`Ctrl-P` also opens it from modals. It lists only commands valid in the current
context. Modals handle their own keys, so configured keybindings apply only in
Normal mode. Bracketed paste inserts text into the active editor, filter, path
prompt, or palette; multiline text is kept only in multiline editors, and
control characters are discarded.

| Key | Action |
| --- | --- |
| `Enter` | Confirm / next field / save single-line edits |
| `Ctrl-S` | Save multiline and JSON editors |
| `Esc` | Cancel an edit or close an overlay |
| `y` / `n` | Confirm or cancel a delete |
| `y` / `r` / `n` / `Esc` | On "Archive Changed": overwrite, reload from disk, or keep editing |

## Themes

The theme list is assembled when the UI first starts:

1. Four built-ins: `midnight`, `forest`, `ember`, `mono`.
2. Compiled-in snapshots of known Omarchy palettes, so they work even without
   the theme files present.
3. Every theme found at
   `~/.config/omarchy/themes/<name>/colors.toml` (or `$XDG_CONFIG_HOME`).
4. The active Omarchy palette from
   `~/.local/state/omarchy/current/theme` (or `$XDG_STATE_HOME`), which
   overrides a snapshot of the same name.

Set `theme` in the config file to any of:

- a built-in name or alias: `midnight`, `forest`/`green`, `ember`/`sunset`,
  `mono`/`gray`/`grey`/`grayscale`;
- an installed Omarchy theme name, e.g. `lawson-night` or `snow_black`
  (`-`, `_`, spaces, and case are ignored);
- `omarchy`, `auto`, or `active` to follow the desktop theme.

```json5
{
  "theme": "omarchy"
}
```

`t` and the config menu cycle through every theme found for the session. Theme
changes made in the UI last for the session; set `theme` in the config file to
choose the startup theme.

Palettes are read from Omarchy's `colors.toml` and mapped onto the UI: accent
for highlights, foreground/background for text and popups, a background tint
for selection, red/green for errors and success, and yellow/orange for titles.

## Configuration

The config directory is, in order:

1. `$GRAYJAY_EXPORT_TUI_CONFIG`;
2. the platform config directory (on Linux
   `~/.config/grayjay-export-tui`);
3. `./.config` as a fallback.

Each of `config.json5`, `config.json`, `config.yaml`, `config.toml`, and
`config.ini` that exists in that directory is loaded in that order. Built-in
keybinding and style defaults are merged underneath. See
`.config/config.json5` for the shape of a minimal config.

Example:

```json5
{
  "theme": "lawson-night",
  "keybindings": {
    "Normal": {
      "<q>": "Quit",
      "<Ctrl-d>": "Quit",
      "<Ctrl-z>": "Suspend"
    }
  }
}
```

Environment variables:

| Variable | Purpose |
| --- | --- |
| `GRAYJAY_EXPORT_TUI_CONFIG` | Override the config directory. |
| `GRAYJAY_EXPORT_TUI_DATA` | Override the data directory (logs). |
| `GRAYJAY_EXPORT_TUI_LOG_LEVEL` | Log level; `RUST_LOG` takes precedence. |

Logs are written to `grayjay-export-tui.log` in the data directory (defaults to
`~/.local/share/grayjay-export-tui`, falling back to `./.data`).

## Development

With [mise](https://mise.jdx.dev) installed, run `mise trust` once after
checkout, then:

```sh
mise install
mise run preflight
```

`preflight` runs the same format check, clippy, tests, and docs commands as CI.
Tool versions are pinned in `mise.lock`. Without mise, run:

```sh
cargo fmt --all --check
cargo clippy --all-targets --all-features --workspace -- -D warnings
cargo test --locked --all-features --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items --all-features --workspace --examples
```

`.github/workflows/ci.yml` uses the nightly toolchain for these checks.
`AGENTS.md` documents the code layout, paths, and verification details.

Generated documentation assets can be reproduced from the synthetic archive:

- `mise run screenshots` regenerates the nine SVG screenshots in
  `docs/screenshots/`.
- `mise run demo` rebuilds the release binary and synthetic export, then
  records `docs/demo.gif` with [VHS](https://github.com/charmbracelet/vhs)
  from `docs/demo.tape` (requires `vhs` on `PATH`).

## License

MIT. See [LICENSE](LICENSE).
