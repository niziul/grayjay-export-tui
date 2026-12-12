use super::helpers::*;
use super::*;

impl Explorer {
    pub(super) fn save(&mut self, force: bool) {
        let unparsed = self.archive.unparsed_count();
        if unparsed > 0 && !force {
            self.set_status(format!(
                "{unparsed} unparsed item(s) kept as-is; press Ctrl-S to save anyway or r to reload."
            ));
            return;
        }
        let path = self.path.clone();
        let expected = self.disk_state.clone();
        self.save_to(path, Some(expected), false);
    }

    /// Save `path`, optionally requiring the file to still match `expected`.
    ///
    /// `expected` is `None` for Save As to a different path, where the loaded
    /// file's identity is irrelevant. A mismatch opens the external-change
    /// prompt instead of touching the file.
    fn save_to(&mut self, path: PathBuf, expected: Option<DiskState>, save_as: bool) {
        let result = match &expected {
            Some(expected) => self.archive.save_checked(&path, expected),
            None => self.archive.save(&path).map(|()| SaveOutcome::Saved),
        };
        match result {
            Ok(SaveOutcome::Saved) => self.finish_save(path, save_as),
            Ok(SaveOutcome::ChangedOnDisk) => {
                self.pending_external = Some(PendingExternal { path, save_as });
                self.set_mode(InputMode::ConfirmExternalChange);
                self.set_status(
                    "Archive changed on disk. y overwrite, r reload from disk, Esc keep editing.",
                );
            }
            Err(e) => {
                self.pending_external = None;
                if self.mode == InputMode::ConfirmExternalChange {
                    self.set_mode(InputMode::Normal);
                }
                self.set_status(format!("Save failed: {e}"));
                self.send(Action::Error(format!("Save failed: {e}")));
            }
        }
    }

    fn finish_save(&mut self, path: PathBuf, save_as: bool) {
        let unparsed = self.archive.unparsed_count();
        let previous = self.path.clone();
        self.path = path.clone();
        self.disk_state = DiskState::capture(&path).unwrap_or_default();
        self.dirty = false;
        self.undo.clear();
        self.pending_external = None;
        self.set_mode(InputMode::Normal);
        let preserved = if unparsed > 0 {
            " (unparsed data preserved verbatim)"
        } else {
            ""
        };
        if save_as {
            self.save_as_buffer.clear();
            if path == previous {
                self.set_status(format!("Saved to {}{preserved}", path.display()));
            } else {
                self.set_status(format!(
                    "Saved to {}{preserved}; now editing this file.",
                    path.display()
                ));
            }
        } else {
            self.set_status(format!("Saved to {}{preserved}", path.display()));
        }
    }

    pub(super) fn handle_external_change_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => self.overwrite_external_change(),
            KeyCode::Char('r') | KeyCode::Char('R') => {
                self.pending_external = None;
                self.set_mode(InputMode::Normal);
                self.reload();
            }
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                self.pending_external = None;
                self.set_mode(InputMode::Normal);
                self.set_status("Save cancelled; in-memory edits were kept.");
            }
            _ => {}
        }
    }

    fn overwrite_external_change(&mut self) {
        let Some(pending) = self.pending_external.take() else {
            self.set_mode(InputMode::Normal);
            return;
        };
        // Capture the state the user just approved overwriting. If the file
        // changes again while this save is staged, the guard retries the
        // prompt rather than silently replacing newer content.
        let expected = match DiskState::capture(&pending.path) {
            Ok(state) => state,
            Err(e) => {
                self.set_mode(InputMode::Normal);
                self.set_status(format!("Save failed: {e}"));
                self.send(Action::Error(format!("Save failed: {e}")));
                return;
            }
        };
        self.save_to(pending.path, Some(expected), pending.save_as);
    }

    pub(super) fn open_save_as_prompt(&mut self) {
        self.save_as_buffer = self.path.display().to_string();
        self.set_mode(InputMode::SaveAsInput);
        self.set_status("Save as: edit the path, Enter save, Ctrl-U clear, Esc cancel.");
    }

    pub(super) fn handle_save_as_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.save_as_buffer.clear();
                self.set_mode(InputMode::Normal);
                self.set_status("Save as cancelled.");
            }
            KeyCode::Backspace => {
                self.save_as_buffer.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.save_as_buffer.clear();
            }
            KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.apply_save_as(true);
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.save_as_buffer.push(c);
            }
            KeyCode::Enter => self.apply_save_as(false),
            _ => {}
        }
    }

    pub(super) fn apply_save_as(&mut self, force: bool) {
        let raw = self.save_as_buffer.trim().to_string();
        if raw.is_empty() {
            self.set_status("Type a path to save to first.");
            return;
        }
        let path = expand_tilde(&raw);
        let unparsed = self.archive.unparsed_count();
        if unparsed > 0 && !force {
            self.set_status(format!(
                "{unparsed} unparsed item(s) kept as-is; press Ctrl-S to save anyway or Esc to cancel."
            ));
            return;
        }
        // Writing to the current path is still a same-file save and must pass
        // the external-change guard. A different path is an intentional new
        // destination and keeps the old file untouched.
        let expected = (path == self.path).then(|| self.disk_state.clone());
        self.save_to(path, expected, true);
    }

    pub(super) fn request_discard(&mut self, target: DiscardTarget) {
        self.pending_discard = Some(target);
        self.set_mode(InputMode::ConfirmDiscard);
        self.set_status(match target {
            DiscardTarget::Quit => {
                "Unsaved changes. Press y to quit without saving, n or Esc to stay."
            }
            DiscardTarget::Reload => {
                "Unsaved changes. Press y to reload and discard them, n or Esc to cancel."
            }
        });
    }

    pub(super) fn confirm_discard(&mut self) {
        let target = self.pending_discard.take();
        self.set_mode(InputMode::Normal);
        match target {
            Some(DiscardTarget::Quit) => self.send(Action::ForceQuit),
            Some(DiscardTarget::Reload) => self.reload(),
            None => {}
        }
    }

    pub(super) fn reload(&mut self) {
        match ExportArchive::load(&self.path) {
            Ok(a) => {
                self.archive = a;
                self.disk_state = DiskState::capture(&self.path).unwrap_or_default();
                self.dirty = false;
                self.undo.clear();
                self.reset_list();
                self.prop_editor = None;
                self.group_editor = None;
                self.pending_delete = None;
                self.pending_discard = None;
                self.pending_external = None;
                self.set_mode(InputMode::Normal);
                self.set_status("Reloaded from disk.");
            }
            Err(e) => self.set_status(format!("Reload failed: {e}")),
        }
    }
}
