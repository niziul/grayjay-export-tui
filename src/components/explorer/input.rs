use super::helpers::*;
use super::*;

impl Explorer {
    pub(super) fn handle_paste(&mut self, text: &str) {
        match self.mode {
            InputMode::Editing => {
                let multiline = self.edit.as_ref().is_some_and(|edit| {
                    matches!(
                        edit.kind,
                        EditKind::Playlist | EditKind::VideoJson | EditKind::ChannelJson
                    )
                });
                let Some(paste) = sanitize_paste(text, multiline, false) else {
                    self.set_status("Paste was not inserted: this field accepts one line.");
                    return;
                };
                if let Some(edit) = &mut self.edit {
                    edit.buffer.push_str(&paste);
                }
            }
            InputMode::Filter => {
                if let Some(paste) = sanitize_paste(text, true, true) {
                    self.filters[self.tab_index].push_str(&paste);
                    self.reset_list();
                }
            }
            InputMode::MergeInput => {
                if let Some(paste) = sanitize_paste(text, false, false) {
                    self.merge_buffer.push_str(&paste);
                } else {
                    self.set_status("Paste one archive path at a time.");
                }
            }
            InputMode::SaveAsInput => {
                if let Some(paste) = sanitize_paste(text, false, false) {
                    self.save_as_buffer.push_str(&paste);
                } else {
                    self.set_status("Paste one save path at a time.");
                }
            }
            InputMode::PruneInput => {
                if let Some(prune) = &mut self.prune {
                    prune
                        .buffer
                        .extend(text.chars().filter(char::is_ascii_digit));
                }
            }
            InputMode::CommandPalette => self.handle_palette_paste(text),
            _ => {}
        }
    }

    pub(super) fn handle_mouse_wheel(&mut self, mouse: MouseEvent) {
        let down = match mouse.kind {
            MouseEventKind::ScrollUp => false,
            MouseEventKind::ScrollDown => true,
            _ => return,
        };
        let position = Position::new(mouse.column, mouse.row);
        let inside = |region: Option<Rect>| region.is_some_and(|area| area.contains(position));

        match self.mode {
            InputMode::Normal => {
                if inside(self.mouse_regions.list) {
                    if down {
                        self.move_down();
                    } else {
                        self.move_up();
                    }
                } else if inside(self.mouse_regions.detail) || inside(self.mouse_regions.overview) {
                    self.detail_scroll = scroll_offset(self.detail_scroll, down, 1);
                }
            }
            InputMode::Help if inside(self.mouse_regions.help) => {
                self.help_scroll = scroll_offset(self.help_scroll, down, 1);
            }
            InputMode::PropertyList => {
                if inside(self.mouse_regions.property_list) {
                    if down {
                        self.prop_move_down();
                    } else {
                        self.prop_move_up();
                    }
                } else if inside(self.mouse_regions.property_detail)
                    && let Some(state) = &mut self.prop_editor
                {
                    state.detail_scroll = scroll_offset(state.detail_scroll, down, 1);
                }
            }
            InputMode::GroupEditor => {
                if inside(self.mouse_regions.group_list) {
                    if down {
                        self.group_move_down();
                    } else {
                        self.group_move_up();
                    }
                } else if inside(self.mouse_regions.group_detail)
                    && let Some(state) = &mut self.group_editor
                {
                    state.detail_scroll = scroll_offset(state.detail_scroll, down, 1);
                }
            }
            _ => {}
        }
    }
}
