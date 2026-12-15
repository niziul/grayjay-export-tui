# Improvement plan

Work list for the ideas reviewed after the 0.1.0 release. Each row is one
short-lived branch and one PR, so `master` stays deployable and every change is
reviewable and revertible.

## Workflow rules

- **Trunk-based**: branch off `master`, merge within 1–3 days, delete the branch.
- **One concern per PR**, ~100–300 lines. Formatting/refactors never mixed with
  behavior.
- **Atomic commits** with conventional types (`fix:`, `feat:`, `test:`,
  `chore:`, `docs:`, `refactor:`); the body explains *why*.
- **Every PR ships with**: a test (or a manual-verification note for pure UI), a
  `CHANGELOG.md` line under `## [Unreleased]`, and a README touch-up when the
  behavior is user-facing.
- **Merge only green**: `gh pr merge --rebase --delete-branch`. No force-push to
  `master`.
- **Version from tags**: release tags are the source of truth. Do not promise a
  release number until the release commit and included changes are confirmed;
  only `Cargo.toml` is bumped by hand.

## Roadmap

Status: `[ ]` not started · `[~]` in progress · `[x]` merged.

### Foundations

| # | Branch | Scope | Status |
|---|--------|-------|--------|
| 0 | `docs/plan` | This document | [x] |
| 1 | `chore/green-ci` | CI trigger branch, rustfmt, clippy, drop `human-panic` | [x] |
| 2 | `test/archive-fixtures` | Synthetic archive fixture, round-trip + unknown-entry tests | [x] |

### Safety series

| # | Branch | Scope | Status |
|---|--------|-------|--------|
| 3 | `fix/atomic-save` | Temp file + rename, `.bak` rotation, restore on error | [x] |
| 4 | `fix/preserve-unparsed` | Never drop entries/history rows that fail to parse; warn and block save | [x] |
| 5 | `fix/unsaved-guard` | Confirm before quit and before reload when `dirty` | [x] |

### Features and polish

| # | Branch | Scope | Status |
|---|--------|-------|--------|
| 6 | `feat/ezip` | Open unencrypted `.ezip` auto-backups; clear error when encrypted | [x] |
| 7 | `feat/filter` | `/` incremental filter per tab, `Esc` clears, `filtered/total` in title | [x] |
| 8 | `feat/undo` | Snapshot stack (20), `u` restores, cleared by save/reload | [x] |
| 9 | `feat/sort-dedupe` | Sort keys per tab; dedupe URLs via confirm modal (undoable) | [x] |
| 10 | `feat/history-prune` | Delete older than N days / keep last N, through the confirm modal | [x] |
| 11 | `feat/merge-exports` | Merge subscriptions, playlists and groups from another export | [x] |
| 12 | `feat/cache-rebuild` | Rebuild `cache_videos` / `cache_channels`, drop orphans | [x] |
| 13 | `feat/save-as` | `S` writes to a new path and updates the session path | [x] |
| 14 | `feat/mouse-paste` | Enable mouse capture and bracketed paste; implement wheel scrolling and safe paste handling | [x] |
| 15 | `feat/footer-hints` | Complete contextual key hints and add actionable empty states across sections | [x] |
| 16 | `chore/cli-ergonomics` | Git SHA in `-V`; discover the newest matching export when no path is supplied | [x] |
| 17 | `fix/external-change-guard` | Detect changes to the opened archive and prevent silent overwrite | [x] |
| 18 | `feat/command-palette` | Search and run context-valid actions from a keyboard palette | [x] |
| 19 | `feat/startup-logo` | Show the bundled Grayjay SVG in a themed welcome menu when no export is discovered | [x] |
| 20 | `feat/plugin-catalog-import` | Browse the live Grayjay plugin catalog and import selected plugins into an archive | [ ] |

Order rationale: tests before model changes (2 → 3, 4), undo before destructive
features (8 → 9, 10), atomic save before save-as (3 → 13), and safety before
`.ezip` so a real phone backup is never written by the unsafe save path.
The remaining work is ordered by user-facing interaction first, then CLI
convenience. PR16 can be developed independently. PR19 is a focused startup
and rendering change; it must not alter the normal banner or leave the terminal
in graphics mode after the splash exits.

## Per-PR detail

### 1 · `chore/green-ci`

```
chore: run CI on the default branch
chore: drop the unused human-panic dependency
style: format src/model.rs
refactor: clear clippy findings without behavior change
docs: record a clean lint/format baseline
```

- `ci.yml`: `branches: [master, main]` (the repo's default branch is `master`;
  `push` currently never runs there).
- Drop `human-panic` and its release-only panic block; color-eyre already prints
  the report.
- `rustfmt` the two `src/model.rs` diffs.
- Clippy: collapse the `if` in `src/errors.rs`, return `get_data_dir`/
  `get_config_dir`/`parse_key_sequence` expressions directly, remove the unused
  `GroupJson` variant and its match arms, remove `key_event_to_string`, remove
  the unused `AppConfig::{data_dir, config_dir}` fields.
- `Tui::{mouse, paste, resume}` get `#[expect(dead_code, reason = "enabled by
  feat/mouse-paste")]` instead of deletion.
- Definition of done: all four CI jobs green.

### 2 · `test/archive-fixtures`

```
test: add a synthetic export archive fixture
test: assert load/save round-trip and unknown-entry preservation
test: assert malformed history rows are reported
```

- The crate is a binary, so tests live in a `#[cfg(test)] mod tests` in
  `src/model.rs` (same pattern as `config.rs`, `theme.rs`, `explorer.rs`), not
  `tests/`.
- Builder writes a zip to a scratch directory under `std::env::temp_dir()`; no
  new dev-dependency.
- Cases: every modeled store, one unknown `stores/FutureStore`, one truncated
  JSON entry, one malformed history row.
- Happy-path assertions land here; the preservation assertions that fail against
  today's code land in PR 4 so this branch stays green.

### 3 · `fix/atomic-save`

```
fix: write the archive to a temp file and rename it
fix: keep the previous archive as .bak on save
test: cover atomic save and backup rotation
docs: document save and backup behavior
```

- `save()` writes `path.tmp`, `sync_all`, rotates `path` → `path.bak`, renames.
- A blocked staging path (a directory at `path.tmp`) leaves the original
  untouched and creates no backup.

### 4 · `fix/preserve-unparsed`

```
fix: keep archive entries that fail to parse
fix: preserve malformed history rows verbatim
feat: report skipped entries in the status bar
test: cover parse-failure preservation
```

- Failed entries are re-emitted byte-for-byte; malformed history rows are kept
  as raw strings alongside parsed ones.
- `s` is refused while anything failed to parse unless forced.
- Definition of done: load a fixture with a broken store → save → bytes are
  unchanged.

### 5 · `fix/unsaved-guard`

```
feat: confirm before quitting with unsaved changes
feat: confirm before reloading over unsaved changes
test: render and dismiss the discard confirmation
```

- New `InputMode::ConfirmDiscard`, reusing the delete-confirm drawing.
- Smallest possible `App` hook (`Component::can_quit()` or a `QuitRequested`
  action).

### 6–14 · completed features

PRs 6–14 are marked merged in the roadmap. Their detailed implementation
acceptance criteria are retained in their PRs, changelog entries, and tests;
avoid reopening them as unfinished work unless a regression is found.

### 15 · `feat/footer-hints`

Some contextual footer hints already exist for individual sections. Complete
the coverage instead of replacing the existing section-specific behavior.

- Audit every tab/section and show only actions that are valid in that context.
- Ensure the hint text agrees with actual key handling and modal state; do not
  advertise shortcuts that are unavailable or silently ignored.
- Add useful empty-state text for empty collections. Each message should explain
  what the section contains and, where applicable, the next available action
  (add, import, rebuild, or navigate elsewhere).
- Distinguish a genuinely empty collection from a filtered-to-zero result.
- Keep hints and empty states readable in narrow terminals; truncate or wrap
  deliberately rather than allowing the footer to push out the main content.
- Tests: render tests for every section's empty state, filtered-empty state, and
  contextual footer; manual 120×30 and narrow-terminal verification.
- Definition of done: no section presents a blank list without explanation, and
  every displayed shortcut is valid in the current context.

### 16 · `chore/cli-ergonomics`

- Change the positional archive argument to `Option<PathBuf>` so the program can
  distinguish an explicitly supplied path from an omitted path.
- When a path is supplied, use it exactly as requested; do not silently fall
  back to another archive if it is missing or invalid.
- When omitted, search the documented input directory for matching
  `export_*.zip` files and select the newest by a clearly defined rule
  (prefer parsed export timestamp in the filename; use modification time only
  as a documented fallback for names without a parseable timestamp).
- Decide and document whether `.ezip` backups participate in automatic
  discovery. Do not include encrypted backups as if they were readable exports.
- If no candidate exists, print an actionable error that explains how to pass a
  path explicitly.
- Expose the build Git SHA in `-V` alongside the existing version. Use a short
  SHA for display and a stable fallback such as `unknown` when metadata is
  unavailable (for example, source archives without a Git checkout).
- Tests: explicit path wins; newest timestamp wins; malformed timestamp fallback;
  no candidates; non-matching files ignored; version output with and without
  Git metadata.
- Definition of done: existing explicit-path usage remains backward compatible,
  and no-path startup is deterministic and documented.

### 17 · `fix/external-change-guard`

- Record the loaded archive's disk identity; do not rely on modification time
  alone.
- Before saving to the current path, detect whether the file changed since it
  was loaded or last saved.
- If it changed, preserve in-memory edits and offer reload or explicit
  overwrite. Never silently discard either side's changes.
- Recheck immediately before replacement, and define behavior for Save As,
  missing/replaced files, and read errors.
- Tests: unchanged save; externally modified/replaced archive; reload and
  explicit overwrite with dirty state; missing file and read errors.
- Update the README's save-safety description and add a changelog entry.
- Definition of done: same-path save cannot quietly overwrite a changed
  archive.

### 18 · `feat/command-palette`

- Add a searchable palette for existing actions; reuse their current handlers.
- Show only actions valid for the section, selection, and active modal.
- Support fuzzy filtering, keyboard navigation, execution, and cancellation;
  preserve the current view and selection when dismissed.
- Keep current keybindings and the help overlay.
- Tests: matching, context-sensitive availability, dispatch, empty results,
  and cancel without changing archive state; manually verify narrow terminals
  and modal states.
- Update README keybindings and add a changelog entry.
- Definition of done: palette actions invoke the same behavior as shortcuts.

### 19 · `feat/startup-logo`

- Use `assets/grayjay-logo.svg` as the bundled source artwork. This file is
  already present in the working tree; confirm it is the intended artwork and
  include it in the feature change. The executable must use the bundled asset
  at runtime.
- With an explicit archive path, load it directly and skip the welcome menu.
  Without a path, keep newest `export_*.zip` discovery and open that archive
  directly when found. Only when none is found, enter the themed welcome menu.
- The no-export welcome menu (titled with the build version) offers Open Export and Quit. Open Export prompts
  for a relative or absolute archive path; missing paths can be corrected in
  the prompt. After loading, continue into the existing Explorer view with its
  current banner.
- Center and scale the logo in the welcome panel. Do not show the welcome panel
  in Overview, empty collections, or later redraws.
- Render the bundled SVG through a supported terminal image protocol when
  available. Do not bundle authored ASCII art; when no graphics protocol is
  available ratatui-image may use its halfblock rendering, and the welcome menu
  must remain fully usable either way.
- Keep image-protocol output and terminal cleanup isolated so normal Ratatui
  drawing resumes cleanly and terminal state is restored on exit or error.
- Tests: optional discovery returns no-match separately from read errors;
  newest discovery and explicit paths remain unchanged; welcome selection,
  quit, path correction, and startup routing. Manually verify graphics and
  plain terminals, explicit paths, discovered exports, and the no-export flow.
- Add the startup behavior to the README and a changelog entry.
- Definition of done: explicit and discovered paths open directly; when no
  export is found, users can select an archive from the welcome menu, then the
  existing TUI behaves as before and terminal state is restored on exit.

### 20 · `feat/plugin-catalog-import`

- Add a catalog view within the Plugins tab, switched from the archive plugin
  view. Fetch catalog data when requested and provide a refresh action.
- Show catalog entry names and descriptions. Fetch the selected entries' config
  JSON to obtain their canonical plugin IDs and source URLs.
- Support selecting multiple entries and importing them explicitly. Add each as
  `ID → source URL`, initialize its settings map empty, and skip IDs already in
  the archive with an imported/skipped count.
- Catalog browsing and selection do not dirty the archive. A successful import
  creates an undo snapshot and marks the archive dirty; canceling or failed
  fetches leave it unchanged.
- Tests: catalog and manifest parsing, malformed/missing fields, multi-select
  import, duplicate IDs, empty settings, undo, cancel, and fetch failures. Manually
  verify switching views and loading, empty, and error states.
- Update the README and changelog. Definition of done: users can review and
  import selected catalog plugins without losing existing archive entries.

## Per-PR routine

```sh
git switch -c feat/filter master
# small commits as you go
cargo +nightly fmt --all --check
cargo +nightly clippy --all-targets --all-features --workspace -- -D warnings
cargo +nightly test --locked --all-features --workspace
RUSTDOCFLAGS='-D warnings' cargo +nightly doc --no-deps --document-private-items \
  --all-features --workspace --examples
git diff --staged --check
git push -u origin feat/filter
gh pr create --fill --base master
gh pr merge --rebase --delete-branch
```

UI PRs (5, 7, 9, 14, 15, 18, 19, 20) also attach a 120×30 tmux capture and render tests in
`explorer.rs`'s test module. PR bodies use **What / Why / How tested /
Screenshots / Changelog / Didn't touch**.

## Parallelism

Most UI features touch the Explorer, so the remaining UI PRs (19 and 20)
should be implemented and integrated serially to reduce conflicts.

- PR16 (`src/cli.rs`, `src/main.rs`, `build.rs`) is already complete and can be
  developed independently of the remaining UI work.
- PRs 3, 4, and 6 historically shared `src/model.rs`; they are already merged.
  Do not treat them as parallel work remaining on the roadmap.
- PR1 touched several files and was a prerequisite for the rest; it is complete.

The optional `refactor/split-explorer` extraction has been completed before
PR 15. The implementation now lives under `src/components/explorer/` as
feature modules (`component`, `view`, `editor`, `groups`, `properties`,
`tools`, `save`, `input`, `helpers`, `tests`) instead of one module per tab,
because the tabs share one `Explorer` state; the split is behavior-preserving.

## Release bookkeeping

- `CHANGELOG.md` is added in PR 1 with `## [Unreleased]`; every user-visible PR
  appends one line.
- PRs 0–18 are marked complete in this plan. The v0.1.1/v0.2.0 milestones were
  the original intended release sequence, not proof that either tag was created.
  Verify the actual tags and release history before deciding the next version.
- Do not retroactively tag an old commit as the next release without checking
  whether that tag already exists and whether users have consumed later builds.
  Prefer releasing the current, tested `master` with an accurate changelog.
- Before tagging: smoke-test `cargo build --release`, verify the changelog and
  version metadata, regenerate the nine screenshots with
  `mise run screenshots`, and re-record `docs/demo.gif` with `mise run demo`
  if the UI has changed.
- Tag with `git tag -a vX.Y.Z`, push the tag, and use `gh release create` with
  the corresponding changelog section.

## Risks

- **PR 4 is the only one that can regress loading.** Land PR 2 first, keep raw
  bytes as the fallback, and test against a real export plus a corrupted one.
- **Undo (PR 8) must land before dedupe/prune (PR 9, 10)**; those are the first
  irreversible operations.
- **Fixtures are synthetic**, so no personal export data lands in a public repo.
- **PR 1 must land first**, otherwise `master` has no CI enforcement to gate the
  rest; it is already complete.
- **Terminal lifecycle is part of mouse/paste correctness**: capture modes must
  be restored after normal exit, errors, and suspend/resume.
- **Automatic archive selection can surprise users**: an explicitly supplied
  path must always take precedence, and discovery rules must be visible in
  `--help`/README documentation.
