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
        match self.archive.save(&self.path) {
            Ok(()) => {
                self.dirty = false;
                self.undo.clear();
                if unparsed > 0 {
                    self.set_status(format!(
                        "Saved to {} (unparsed data preserved verbatim)",
                        self.path.display()
                    ));
                } else {
                    self.set_status(format!("Saved to {}", self.path.display()));
                }
            }
            Err(e) => {
                self.set_status(format!("Save failed: {e}"));
                self.send(Action::Error(format!("Save failed: {e}")));
            }
        }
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
        let previous = self.path.clone();
        match self.archive.save(&path) {
            Ok(()) => {
                self.path = path.clone();
                self.dirty = false;
                self.undo.clear();
                self.save_as_buffer.clear();
                self.set_mode(InputMode::Normal);
                let preserved = if unparsed > 0 {
                    " (unparsed data preserved verbatim)"
                } else {
                    ""
                };
                if path == previous {
                    self.set_status(format!("Saved to {}{preserved}", path.display()));
                } else {
                    self.set_status(format!(
                        "Saved to {}{preserved}; now editing this file.",
                        path.display()
                    ));
                }
            }
            Err(e) => {
                self.set_status(format!("Save failed: {e}"));
                self.send(Action::Error(format!("Save failed: {e}")));
            }
        }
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
                self.dirty = false;
                self.undo.clear();
                self.reset_list();
                self.prop_editor = None;
                self.group_editor = None;
                self.pending_delete = None;
                self.pending_discard = None;
                self.set_mode(InputMode::Normal);
                self.set_status("Reloaded from disk.");
            }
            Err(e) => self.set_status(format!("Reload failed: {e}")),
        }
    }
}
