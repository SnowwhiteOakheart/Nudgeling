//! What a window shows: its buttons, fields and texts, as the system tells
//! programs for people who cannot see the screen.

use nudgeling_protocol::ScreenRect;

/// What something in a window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    /// To press, switch or choose: buttons, links, menu entries, tabs, boxes.
    Press,
    /// To write into.
    Field,
    /// An entry of a list, a table or a tree.
    Entry,
    /// Only to read.
    Text,
    /// Shows how far something is, in percent; `None` if it does not tell.
    Progress(Option<u8>),
}

/// Something visible in a window. What is written in a field is never read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    /// Its label; empty only for [`ControlKind::Progress`].
    pub name: String,
    /// What it is.
    pub kind: ControlKind,
    /// The part of it inside the window, in physical desktop pixels.
    pub area: ScreenRect,
    /// It can be used right now.
    pub is_enabled: bool,
}
