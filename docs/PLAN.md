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
- **Version from tags**: 0.1.1 for the safety series, 0.2.0 for the feature
  series. The tag is the source of truth; only `Cargo.toml` is bumped by hand.

## Roadmap

Status: `[ ]` not started · `[~]` in progress · `[x]` merged.

### Foundations

| # | Branch | Scope | Status |
|---|--------|-------|--------|
| 0 | `docs/plan` | This document | [x] |
| 1 | `chore/green-ci` | CI trigger branch, rustfmt, clippy, drop `human-panic` | [x] |
| 2 | `test/archive-fixtures` | Synthetic archive fixture, round-trip + unknown-entry tests | [x] |

### Safety → v0.1.1

| # | Branch | Scope | Status |
|---|--------|-------|--------|
| 3 | `fix/atomic-save` | Temp file + rename, `.bak` rotation, restore on error | [x] |
| 4 | `fix/preserve-unparsed` | Never drop entries/history rows that fail to parse; warn and block save | [x] |
| 5 | `fix/unsaved-guard` | Confirm before quit and before reload when `dirty` | [x] |

### Features → v0.2.0

| # | Branch | Scope | Status |
|---|--------|-------|--------|
| 6 | `feat/ezip` | Open unencrypted `.ezip` auto-backups; clear error when encrypted | [x] |
| 7 | `feat/filter` | `/` incremental filter per tab, `Esc` clears, `filtered/total` in title | [x] |
| 8 | `feat/undo` | Snapshot stack (20), `u` restores, cleared by save/reload | [x] |
| 9 | `feat/sort-dedupe` | Sort keys per tab; dedupe URLs via confirm modal (undoable) | [ ] |
| 10 | `feat/history-prune` | Delete older than N days / keep last N, through the confirm modal | [ ] |
| 11 | `feat/merge-exports` | Merge subscriptions, playlists and groups from another export | [ ] |
| 12 | `feat/cache-rebuild` | Rebuild `cache_videos` / `cache_channels`, drop orphans | [ ] |
| 13 | `feat/save-as` | `S` writes to a new path and updates the session path | [ ] |
| 14 | `feat/mouse-paste` | Enable wheel scroll + bracketed paste; drop dead-code expectations | [ ] |
| 15 | `feat/footer-hints` | Per-tab key hints and empty-state placeholders | [ ] |
| 16 | `chore/cli-ergonomics` | Git SHA in `-V`; default to the newest `export_*.zip` | [ ] |

Order rationale: tests before model changes (2 → 3, 4), undo before destructive
features (8 → 9, 10), atomic save before save-as (3 → 13), and safety before
`.ezip` so a real phone backup is never written by the unsafe save path.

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

### 6–16 · features and polish

Each is one branch, 1–4 atomic commits, tests where the change is testable, and
a changelog line. The table above is the scope definition; the rules in
"Workflow rules" apply unchanged.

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

UI PRs (5, 7, 9, 14, 15) also attach a 120×30 tmux capture and render tests in
`explorer.rs`'s test module. PR bodies use **What / Why / How tested /
Screenshots / Changelog / Didn't touch**.

## Parallelism

Almost every feature touches `src/components/explorer.rs`, so the feature series
is serial. Only these are independent enough for worktrees:

- PR 3, 4, 6 (`src/model.rs`) alongside PR 16 (`src/cli.rs`, `build.rs`).
- PR 1 touches several files and must land alone first.

If `explorer.rs` passes ~3500 lines after PR 12, insert an optional
`refactor/split-explorer` PR (one module per tab, no behavior change) before
PR 13–15.

## Release bookkeeping

- `CHANGELOG.md` is added in PR 1 with `## [Unreleased]`; every user-visible PR
  appends one line.
- **v0.1.1** after PR 5: safety fixes only.
- **v0.2.0** after PR 16: features and polish. Re-capture the nine screenshots
  with `optipng` before tagging.
- Tag with `git tag -a vX.Y.Z`, push the tag, and use `gh release create` with
  the changelog section. Smoke-test `cargo build --release` first.

## Risks

- **PR 4 is the only one that can regress loading.** Land PR 2 first, keep raw
  bytes as the fallback, and test against a real export plus a corrupted one.
- **Undo (PR 8) must land before dedupe/prune (PR 9, 10)**; those are the first
  irreversible operations.
- **Fixtures are synthetic**, so no personal export data lands in a public repo.
- **PR 1 must land first**, otherwise `master` has no CI enforcement to gate the
  rest.
