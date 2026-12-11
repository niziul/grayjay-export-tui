# AGENTS.md

## Verification
- CI (`.github/workflows/ci.yml`) uses the **nightly** toolchain; there is no `rust-toolchain` file.
- Tests: `cargo test --locked --all-features --workspace` (81 tests in `src/config.rs`, `src/theme.rs`, `src/model.rs`, `src/components/explorer/`); focused: `cargo test <test_name>`.
- Other CI commands: `cargo fmt --all --check`, `cargo clippy --all-targets --all-features --workspace -- -D warnings`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items --all-features --workspace --examples`.
- Baseline is clean: `fmt --check`, `clippy -D warnings`, tests and docs all pass on nightly. Run the four commands above before committing.

## Wiring
- Single binary crate: `src/main.rs` parses CLI and loads the zip up front; `src/app.rs` runs the event/action loop; `src/tui.rs` owns the crossterm event task; `src/components.rs` defines the `Component` trait.
- `src/components/explorer.rs` is the only component and owns all archive editing UI. It has its own `InputMode` and sends `Action::SetEditing` so `App` bypasses configured keybindings while a modal editor is open. Key handling outside `Mode::Normal` lives in Explorer, not in config. `?` opens help, `c` opens the config menu, `t` cycles themes; theme changes are session-only unless `theme` is set in config. The implementation is split under `src/components/explorer/`: `component.rs` (trait impl and event/draw routing), `view.rs` (text and modal drawing), `hints.rs` (contextual footer and empty states), `editor.rs`, `groups.rs`, `properties.rs`, `tools.rs`, `save.rs`, `input.rs`, and `helpers.rs`.
- `src/theme.rs` builds a theme registry at first use: the four built-ins, compiled-in snapshots of known Omarchy palettes, then themes discovered from `~/.config/omarchy/themes/*/colors.toml`, with the active Omarchy palette (`~/.local/state/omarchy/current/theme`) overriding by name. `theme = "omarchy"` (or `auto`/`active`) follows the desktop; any installed theme name (e.g. `lawson-night`) selects it directly.
- `.config/config.json5` is compiled in via `include_str!` in `src/config.rs` and merged with user config; its keybindings are Normal-mode quit/suspend only.

## Paths and logging
- Env vars keep the underscored prefix from `CARGO_CRATE_NAME`: `GRAYJAY_EXPORT_TUI_CONFIG`, `GRAYJAY_EXPORT_TUI_DATA`, `GRAYJAY_EXPORT_TUI_LOG_LEVEL`; `.envrc` exports the same names.
- Fallbacks are `./.config` and `./.data`; logs go to `grayjay-export-tui.log` in the data dir. `RUST_LOG` takes precedence over the app log-level var.
- `main()` calls `prctl(PR_SET_NAME)` on Linux so `ps`/top and bars show `grayjay-tui`; the kernel caps comm at 15 bytes, so the full binary name would appear truncated.

## Archive I/O
- `src/model.rs` `ExportArchive::load/save` map fixed zip entry names; unmodeled entries are preserved via `extra_entries`. `history` and `stores/subscription_groups` are JSON string arrays holding serialized JSON, parsed a second time.
- Entries that fail to parse are kept in `unparsed_entries` and re-emitted byte-for-byte; bad history/group rows stay in `unparsed_history` / `unparsed_subscription_groups`. `load_warnings` drives the status bar, and the Explorer blocks `s` until `Ctrl-S` confirms a save.
- `.ezip` auto-backups are an 8-byte header (`11 22 33 44`, `GJ`, version `1`, flags with `0x01` = encrypted) followed by a normal zip. `ezip_header()` skips it on load and stores it in `source_prefix` so `save` writes it back; encrypted and legacy headers fail before the zip is parsed.
- Explorer's `s` saves to the CLI path. `ExportArchive::save` stages the new zip in `<path>.tmp`, copies the old file to `<path>.bak`, then renames the staged file into place, so a failed write cannot truncate the export. `r` reloads from disk and discards unsaved edits, and both reload and quit show a `ConfirmDiscard` modal when `dirty`. `S` prompts for a new path, applies the same unparsed guard (Ctrl-S forces), and makes that path the session path.
- Explorer keeps a 20-entry undo stack of `(archive, dirty)` snapshots. Edits, deletes, and group-URL removal push a snapshot; `u` restores one and save/reload clear the stack. `o` changes only the display order per tab; `d` removes exact duplicate trimmed URLs from Subscriptions, per group in Groups, and History after the confirm modal, and is undoable. On History, `p` opens a prune menu (older than N days, or keep newest N by `datetime`); it stages `DeleteTarget::HistoryPrune` and applies only after confirmation, with an undo snapshot. `m` loads another archive and merges subscriptions, playlists, and groups (groups matched by id, else case-insensitive name) with trimmed-URL dedupe, also undoable. `R` keeps only cached videos whose `url`/`share_url` is still in history or a playlist URL line, and only cached channels whose `url`/`url_alternatives` is still a subscription or group URL.
