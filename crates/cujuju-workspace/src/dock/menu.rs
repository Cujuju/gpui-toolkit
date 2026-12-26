//! What a panel's context menu offers, and why a row is unavailable.

use std::fmt;

use super::state::DockState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelCommand {
    Pin,
    Unpin,
    Close,
    CloseOthers,
    CloseAll,
    MoveUp,
    MoveDown,
    ResetSizes,
}

impl PanelCommand {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pin => "Pin",
            Self::Unpin => "Unpin",
            Self::Close => "Close",
            Self::CloseOthers => "Close Others",
            Self::CloseAll => "Close All",
            Self::MoveUp => "Move Up",
            Self::MoveDown => "Move Down",
            Self::ResetSizes => "Reset Sizes",
        }
    }
}

/// Why a row is disabled. `Display` gives the text for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelMenuBlock {
    AlreadyClosed,
    NothingElseToClose,
    NothingToClose,
    ReorderOff,
    NotInOrder,
    AlreadyFirst,
    AlreadyLast,
    NoSizes,
}

impl fmt::Display for PanelMenuBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::AlreadyClosed => "This panel is already closed",
            Self::NothingElseToClose => "Every other open panel is pinned",
            Self::NothingToClose => "Every open panel is pinned",
            Self::ReorderOff => "Reordering is turned off for this group",
            Self::NotInOrder => "This panel has no place in the order",
            Self::AlreadyFirst => "Already first",
            Self::AlreadyLast => "Already last",
            Self::NoSizes => "No panel has been resized",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelMenuItem {
    pub command: PanelCommand,
    pub shortcut: Option<&'static str>,
    pub blocked: Option<PanelMenuBlock>,
}

/// The menu for `id`, as sections a divider separates.
pub fn panel_menu(state: &DockState, id: &str) -> Vec<Vec<PanelMenuItem>> {
    use PanelCommand::*;
    let item = |command, blocked| PanelMenuItem {
        command,
        shortcut: None,
        blocked,
    };
    let when = |blocked: bool, reason| blocked.then_some(reason);

    let pin = if state.is_pinned(id) { Unpin } else { Pin };
    let pinnable = state.spec(id).is_some_and(|spec| spec.pinnable);
    let any_other = state.bulk_closable().any(|open| open != id);
    let any = state.bulk_closable().next().is_some();
    let sized = state
        .sizes()
        .keys()
        .any(|sized| state.spec(sized).is_some());

    let reorderable = state.options.reorderable;
    let at = state.order().position(|other| other == id);
    let last = state.order().count().checked_sub(1);
    let move_item = |command, edge, reason, shortcut| PanelMenuItem {
        command,
        shortcut: reorderable.then_some(shortcut),
        blocked: match at {
            _ if !reorderable => Some(PanelMenuBlock::ReorderOff),
            None => Some(PanelMenuBlock::NotInOrder),
            at => when(at == edge, reason),
        },
    };

    let sections = [
        Vec::from_iter(pinnable.then(|| item(pin, None))),
        vec![
            item(
                Close,
                when(!state.is_open(id), PanelMenuBlock::AlreadyClosed),
            ),
            item(
                CloseOthers,
                when(!any_other, PanelMenuBlock::NothingElseToClose),
            ),
            item(CloseAll, when(!any, PanelMenuBlock::NothingToClose)),
        ],
        vec![
            move_item(MoveUp, Some(0), PanelMenuBlock::AlreadyFirst, "Alt+↑"),
            move_item(MoveDown, last, PanelMenuBlock::AlreadyLast, "Alt+↓"),
        ],
        vec![item(ResetSizes, when(!sized, PanelMenuBlock::NoSizes))],
    ];
    sections
        .into_iter()
        .filter(|section| !section.is_empty())
        .collect()
}

impl DockState {
    pub fn run_command(&mut self, id: &str, command: PanelCommand) {
        match command {
            PanelCommand::Pin | PanelCommand::Unpin => self.toggle_pin(id),
            PanelCommand::Close => self.set_open(id, false),
            PanelCommand::CloseOthers => {
                let others = self.bulk_closable().filter(|open| *open != id);
                for other in others.map(str::to_owned).collect::<Vec<_>>() {
                    self.set_open(&other, false);
                }
            }
            PanelCommand::CloseAll => self.collapse_all(),
            PanelCommand::MoveUp => self.move_by(id, -1),
            PanelCommand::MoveDown => self.move_by(id, 1),
            PanelCommand::ResetSizes => self.reset_sizes(),
        }
    }
}
