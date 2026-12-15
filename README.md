# Grayjay Export TUI

A terminal UI for viewing and editing [Grayjay](https://grayjay.app) export
archives: subscriptions, subscription groups, history, playlists, plugins,
videos, channels, and plugin/archive settings.

![Grayjay Export TUI demo](docs/demo.gif)

Written in Rust with [ratatui](https://ratatui.rs), it loads the export zip up
front, edits it in memory, and writes it back in place.

When no archive path is provided, the app opens the newest `export_*.zip` in
the current directory. If none is found, a welcome menu lets you enter an
archive path. Passing a path opens that archive directly. When the process is
not attached to a terminal (scripts, CI), no menu is possible, so the error
still explains how to pass a path. The menu explains why it appeared (no `export_*.zip` found in the current directory) and uses `o` to open an export and `q`/`Esc`/`Ctrl-C` to quit. It renders the bundled logo through the terminal's image protocol (Kitty, Sixel, or iTerm2); without one, it falls back to block characters and stays fully keyboard-operable.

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

Screenshots are generated from a synthetic archive with `mise run screenshots`.
The hero GIF is recorded with [VHS](https://github.com/charmbracelet/vhs) from
`docs/demo.tape` using the same synthetic archive, so neither asset contains
personal export data. Regenerate it with `mise run demo` (requires `vhs` on
`PATH`).

## Install

Requires a recent Rust toolchain (edition 2024, let-chains; CI uses nightly).

```sh
cargo build --release
```

The binary is `target/release/grayjay-export-tui`.

### Development

With [mise](https://mise.jdx.dev) installed, run `mise trust` once after
checkout, then:

```sh
mise install
mise run preflight
```

`preflight` runs the same format check, clippy, tests, and docs commands as CI.
Tool versions are pinned in `mise.lock`.

## Usage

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

`-V` also prints where configuration and data are read from, which is handy
when a setting seems to be ignored, and the short build Git SHA (`unknown`
outside a Git checkout).

When `PATH` is omitted, the program searches the current directory for
`export_*.zip` and opens the file with the newest parsed
`export_YYYY-MM-DD_HHMM[SS]` timestamp. Files without a parseable timestamp are
ranked by modification time only when no timestamped file exists. `.ezip`
backups are not discovered automatically; pass one explicitly, so an encrypted
backup is never opened implicitly. If nothing matches, an interactive launch
opens the welcome menu; a non-interactive launch prints an error showing how to
pass a path. A supplied path is always used exactly as given: a missing or
invalid file is an error, not a reason to fall back to another archive.

`PATH` can be a normal Grayjay export zip or an unencrypted `.ezip` automatic
backup. Encrypted backups, legacy encrypted headers, and unsupported `.ezip`
versions are rejected with an explanation instead of being parsed as garbage.
Saving an opened `.ezip` preserves its 8-byte header.

### Saving

`s` writes the archive back to the path it was opened from. The write is atomic:
the new archive is staged in a `.tmp` file and swapped in, and the previous
archive is kept next to it as `.bak`. A failed write leaves the original file
untouched. `r` reloads from disk and discards unsaved edits. Quitting and
reloading both ask for confirmation when there are unsaved changes.

The tool remembers the identity of the file it opened (size, modification time,
and, on Unix, device, inode, and change time). If that file changed on disk
before `s` writes to it, the save stops and asks: `y` overwrites, `r` reloads
the file from disk, and `n`/`Esc` keeps the in-memory edits without writing.
The check is repeated immediately before the swap, so a file that changes while
the new archive is being staged still prompts instead of being overwritten.
`S` to a different path is never blocked; `S` back to the current path uses the
same guard.

Entries and history rows that cannot be parsed are kept byte-for-byte instead of
being dropped. The status bar and Overview report how many were skipped, and `s`
stays blocked until you confirm with `Ctrl-S`; the skipped data is still written
back verbatim.

## Keybindings

Normal mode:

| Key | Action |
| --- | --- |
| `h` / `l`, `←` / `→`, `Tab` / `Shift-Tab` | Switch section |
| `j` / `k` | Move selection |
| Mouse wheel | Scroll the pane under the pointer; over lists, move selection |
| `/` | Incremental filter on the current tab (`Esc` clears, `Enter` keeps it) |
| `↑` / `↓` | Scroll the detail pane |
| `PgUp` / `PgDn` | Move selection by 10 |
| `g` / `G`, `Home` / `End` | Jump to first / last item |
| `a` / `e` / `x` (`Delete`) | Add / edit / delete the selected item |
| `u` | Undo the last change (last 20 edits; cleared by save or reload) |
| `o` | Cycle the current tab's sort order: archive, ascending, descending |
| `d` | Remove duplicate URLs on Subscriptions, Groups, or History (asks first) |
| `m` | Merge subscriptions, playlists, and groups from another export |
| `R` | Rebuild the video/channel caches, dropping entries nothing references |
| `Enter` | Edit the selected item; on Groups, open the group editor |
| `s` / `Ctrl-S` / `r` | Save the zip / save despite unparsed data / reload from disk |
| `S` | Save as: write to a new path and keep editing that file |
| `c` | Config menu (theme, settings editors, paths) |
| `t` | Cycle color theme |
| `p` | Edit plugin settings (Plugins) or open the prune menu (History) |
| `Ctrl-P` / `:` | Search and run commands valid for the current section or modal |
| `?` / `F1` | Help |
| `q` / `Ctrl-C` | Quit (confirms unsaved changes) |
| `Ctrl-Z` | Suspend |

Sections: Overview, Settings, Subscriptions, Groups, History, Playlists,
Plugins, Videos, Channels.

The footer shows only the keys that apply to the current section and modal, so
it is a safe reference while learning the UI. An empty section explains what it
holds and the next useful action; if a filter hides every row, the list says so
and points to `/` and `Esc` instead of looking empty.

The command palette works in every mode; `:` opens it from Normal mode and
`Ctrl-P` also opens it from modals. It lists only commands valid in the current
context. Modals handle their own keys, so configured keybindings only apply in
Normal mode. Bracketed paste inserts text into the active editor, filter, or path
prompt; multiline text is kept only in multiline editors, and control
characters are discarded:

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

`t` and the config menu cycle through every theme found for the session.
Theme changes made in the UI are session-only unless `theme` is set in the
config file.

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

```sh
cargo test --locked --all-features --workspace
cargo fmt --all --check
cargo clippy --all-targets --all-features --workspace -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items --all-features --workspace --examples
```

`.github/workflows/ci.yml` uses the nightly toolchain for all of these.
`AGENTS.md` documents the code layout and known baseline lint/format issues.

## License

MIT. See [LICENSE](LICENSE).
