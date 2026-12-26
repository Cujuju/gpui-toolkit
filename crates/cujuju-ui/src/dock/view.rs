use super::detach::Detached;
use super::flyout::Flyout;
use super::metrics::{Density, Metrics};
use super::panel::{DockPanel, PanelEntry, PanelLook};
use super::pointer::Gesture;
use crate::gestures::watch;
use crate::hooks::{EscapeOwner, PointerDrag, watch_held_space};
use crate::popup_menu::PopupMenu;
use cujuju_workspace::dock::{
    AutoHide, DefaultSize, DockEvent, DockOptions, DockSettings, DockState, DuplicatePanel,
    WindowGeometry,
};
use gpui::{
    App, Bounds, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Pixels, Rgba,
    ScrollHandle, SharedString, Subscription, Window,
};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    /// One bordered surface with separators between panels.
    #[default]
    Flush,
    /// Each panel is its own framed card.
    Cards,
}

#[derive(Clone, Debug)]
pub struct DockLook {
    pub appearance: Appearance,
    pub density: Density,
    /// Panels grow open. Ignored when the system asks for less motion.
    pub animated: bool,
    /// The dock's accessible name.
    pub label: SharedString,
}

impl Default for DockLook {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            density: Density::default(),
            animated: false,
            label: "Panels".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DockViewEvent {
    /// The layout changed. Save [`Dock::settings`] on these.
    Changed(DockEvent),
    Detached {
        id: String,
    },
    /// The panel is back in the dock, whether from a button or a closed window.
    Redocked {
        id: String,
    },
    DetachFailed {
        id: String,
        reason: String,
    },
    /// A detached window moved or resized.
    WindowMoved {
        id: String,
        geometry: WindowGeometry,
    },
}

/// A part of the dock whose place on screen other parts need.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Spot {
    Dock,
    Rail,
    /// The rail button, header or column title that stands for a panel.
    Activator(String),
    Panel(String),
    /// A panel's content at its natural height.
    Content(String),
    Overflow,
}

/// Collapsible panels that keep their views while they close, float, move or leave the window.
pub struct Dock {
    pub(super) state: DockState,
    pub(super) auto_hide: AutoHide,
    pub(super) panels: HashMap<String, PanelEntry>,
    pub(super) look: DockLook,
    /// Places in window coordinates, as last laid out.
    pub(super) spots: HashMap<Spot, Bounds<Pixels>>,
    pub(super) activators: HashMap<String, FocusHandle>,
    pub(super) splitters: HashMap<String, FocusHandle>,
    /// The activator Tab returns to.
    pub(super) roving: Option<String>,
    pub(super) flyouts: HashMap<String, Flyout>,
    /// When each panel that is still growing started.
    pub(super) opening: HashMap<String, Instant>,
    pub(super) detached: HashMap<String, Detached>,
    /// Counts window openings, so a late one is told from its successor.
    pub(super) openings: u64,
    pub(super) windows: BTreeMap<String, WindowGeometry>,
    /// The display each window was last on. Displays that differ in scale share coordinates.
    pub(super) displays: HashMap<String, gpui::DisplayId>,
    pub(super) menu: Option<(Entity<PopupMenu>, Subscription)>,
    pub(super) rail_scroll: ScrollHandle,
    /// The pointer is on the rail, with nothing over it.
    pub(super) rail_hovered: bool,
    /// The press now ending began with a menu open, and closed it.
    pub(super) menu_was_open: bool,
    /// Panels whose rail buttons did not fit.
    pub(super) overflowed: Vec<String>,
    pub(super) pointer: PointerDrag,
    pub(super) gesture: Gesture,
    pub(super) escape: EscapeOwner,
    _subscriptions: [Subscription; 7],
}

impl EventEmitter<DockViewEvent> for Dock {}

impl Dock {
    pub fn new(
        options: DockOptions,
        look: DockLook,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let [blur, escape] = watch(window, cx);
        let [space, unfocused, inactive] = watch_held_space(window, cx);
        Self {
            state: DockState::new(options),
            auto_hide: AutoHide::default(),
            panels: HashMap::new(),
            look,
            spots: HashMap::new(),
            activators: HashMap::new(),
            splitters: HashMap::new(),
            roving: None,
            flyouts: HashMap::new(),
            opening: HashMap::new(),
            detached: HashMap::new(),
            openings: 0,
            windows: BTreeMap::new(),
            displays: HashMap::new(),
            menu: None,
            rail_scroll: ScrollHandle::new(),
            rail_hovered: false,
            menu_was_open: false,
            overflowed: Vec::new(),
            pointer: PointerDrag::default(),
            gesture: Gesture::Idle,
            escape: EscapeOwner::new(window, cx),
            _subscriptions: [
                blur,
                escape,
                space,
                unfocused,
                inactive,
                Self::watch_windows(window, cx),
                cx.on_release(Self::close_windows),
            ],
        }
    }

    pub fn state(&self) -> &DockState {
        &self.state
    }

    pub fn look(&self) -> &DockLook {
        &self.look
    }

    /// Changes the layout or options, then reports what changed.
    pub fn edit<R>(
        &mut self,
        change: impl FnOnce(&mut DockState) -> R,
        cx: &mut Context<Self>,
    ) -> R {
        let result = change(&mut self.state);
        self.report(cx);
        result
    }

    pub fn configure(&mut self, change: impl FnOnce(&mut DockLook), cx: &mut Context<Self>) {
        change(&mut self.look);
        cx.notify();
    }

    pub fn add_panel(
        &mut self,
        panel: DockPanel,
        cx: &mut Context<Self>,
    ) -> Result<(), DuplicatePanel> {
        let (spec, entry) = PanelEntry::new(panel);
        let id = spec.id.clone();
        let size = spec.default_size;
        self.state.register(spec)?;
        self.panels.insert(id.clone(), entry);
        if let (Some(DefaultSize::Px(px)), None) = (size, self.state.size_of(&id)) {
            self.state.set_size(&id, px);
        }
        self.report(cx);
        Ok(())
    }

    /// Changes a panel's title and marks. Its behavior changes through [`Self::edit`].
    pub fn update_panel(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut PanelLook),
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = self.panels.get_mut(id) {
            change(&mut entry.look);
            self.title_window(id, cx);
            cx.notify();
        }
    }

    /// Lets go of a panel and closes its window. Its place, size and pin are remembered.
    pub fn remove_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        self.redock(id, cx);
        self.state.unregister(id);
        self.panels.remove(id);
        self.activators.remove(id);
        self.splitters.remove(id);
        self.report(cx);
    }

    /// What to save. Read it back with [`DockSettings::from_saved`].
    pub fn settings(&self) -> DockSettings {
        DockSettings {
            layout: self.state.layout().clone(),
            windows: self.windows.clone(),
        }
    }

    pub fn restore(&mut self, settings: DockSettings, cx: &mut Context<Self>) {
        self.windows = settings.windows;
        self.edit(|state| state.restore(settings.layout), cx);
    }

    /// Sends the model's pending events and drops view state they made stale.
    pub(super) fn report(&mut self, cx: &mut Context<Self>) {
        let shown = self.spots.contains_key(&Spot::Dock);
        let animated = shown && self.look.animated && !cx.reduce_motion();
        for event in self.state.take_events() {
            if let DockEvent::OpenChanged { id, open } = &event {
                if *open && animated && !self.state.is_flyout(id) {
                    let now = cx.background_executor().now();
                    self.opening.insert(id.clone(), now);
                } else {
                    self.opening.remove(id);
                }
                if !open
                    && self.state.is_leaf(id)
                    && let Some(entry) = self.panels.get_mut(id)
                {
                    entry.release();
                }
            }
            cx.emit(DockViewEvent::Changed(event));
        }
        self.auto_hide.sync(&self.state);
        cx.notify();
    }

    pub(super) fn metrics(&self) -> Metrics {
        self.look.density.metrics()
    }

    pub(super) fn cards(&self) -> bool {
        self.look.appearance == Appearance::Cards
    }

    pub(super) fn horizontal(&self) -> bool {
        self.state.options.horizontal()
    }

    pub(super) fn accent(&self, id: &str, cx: &App) -> Rgba {
        self.panels
            .get(id)
            .and_then(|entry| entry.look.accent)
            .unwrap_or(crate::theme::theme(cx).accent)
    }

    pub(super) fn spot(&self, spot: &Spot) -> Option<Bounds<Pixels>> {
        self.spots.get(spot).copied()
    }

    pub(super) fn activator(&mut self, id: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.activators
            .entry(id.to_owned())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    /// Open panels' sizes along the dock's axis, as laid out.
    pub(super) fn measured(&self) -> BTreeMap<String, f64> {
        let horizontal = self.horizontal();
        self.state
            .open_ids()
            .filter_map(|id| {
                let size = self.spot(&Spot::Panel(id.to_owned()))?.size;
                let extent = if horizontal { size.width } else { size.height };
                Some((id.to_owned(), crate::tiling::number(extent)))
            })
            .collect()
    }

    pub(super) fn show_menu(
        &mut self,
        menu: Entity<PopupMenu>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closed = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, _, cx| {
            this.menu = None;
            cx.notify();
        });
        self.menu = Some((menu, closed));
        self.auto_hide.cancel_opening();
        cx.notify();
    }

    /// Keeps the size measured from a panel's content, unless it has one by now.
    pub(super) fn seed_size(&mut self, id: &str, px: f64, cx: &mut Context<Self>) {
        if self.state.size_of(id).is_none() {
            self.edit(|state| state.set_size(id, px), cx);
        }
    }
}
