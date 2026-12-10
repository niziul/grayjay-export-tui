use serde::{Deserialize, Serialize};
use strum::Display;

#[derive(Debug, Clone, PartialEq, Eq, Display, Serialize, Deserialize)]
pub enum Action {
    Tick,
    Render,
    Resize(u16, u16),
    Suspend,
    Resume,
    Quit,
    /// Quit after the user confirmed discarding unsaved changes.
    ForceQuit,
    ClearScreen,
    Error(String),
    Help,
    /// Tell the app whether a modal editor/input is active so global keybindings
    /// (like quit on 'q') do not interfere with text entry.
    SetEditing(bool),
}
