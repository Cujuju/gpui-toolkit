//! A menu opened at a point, with submenus, sliders, checks and button rows.

use crate::HostStyle;
use crate::{
    a11y::A11yDisabledExt,
    controls::{HoldAction, HoldShape, hold_indicator},
    glass::{GlassMenuPalette, glass_menu, host_palette, menu_palette, readable},
    hooks::floating_bounds,
    input::TextInput,
    layer::{
        Layer, LayerKind, Overlay, extent, floating, menu_position, overlay_probe, rect,
        watch_escape, watch_release, watch_touch,
    },
    slider::slider,
    theme::theme,
    tooltip::native_tooltip,
};
use cujuju_core::hold::HoldConfig;
use cujuju_core::overlay::{
    Placement, PointerSample, PopoverPlacement, SubmenuHover, place_at_point, place_submenu,
    submenu_max_height,
};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DispatchPhase, ElementId, Entity, FocusHandle,
    Focusable, KeyDownEvent, MouseMoveEvent, Pixels, Point, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Task, WeakEntity, Window, canvas, div, prelude::*, px,
};
use std::{
    collections::HashMap,
    ops::RangeInclusive,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

static NEXT_LEVEL: AtomicUsize = AtomicUsize::new(0);

const MARGIN: f32 = 4.;
const MIN_WIDTH: f32 = 160.;
const ROW_PADDING_X: f32 = 12.;
const ROW_PADDING_Y: f32 = 5.;
const ICON_WIDTH: f32 = 16.;
const CHECK_WIDTH: f32 = 14.;
const DISABLED_OPACITY: f32 = 0.45;

type Action = Rc<dyn Fn(&mut Window, &mut App)>;
type Icon = Rc<dyn Fn(&mut Window, &mut App) -> Option<AnyElement>>;
type OnSlide = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type Flag = Rc<dyn Fn(&App) -> bool>;
type RenderRow = Rc<dyn Fn(&CustomRow, &mut Window, &mut App) -> AnyElement>;
type RenderHeader = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Clone)]
pub struct MenuItem {
    hold: Option<Duration>,
    indicator: Option<Rc<dyn Fn(f32) -> AnyElement>>,
    label: SharedString,
    on_click: Action,
    danger: bool,
    disabled: bool,
    disabled_reason: Option<SharedString>,
    icon: Option<Icon>,
    keep_open: bool,
    when: Option<Flag>,
    checked: Option<Flag>,
    shortcut: Option<SharedString>,
}

impl MenuItem {
    pub fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            on_click: Rc::new(on_click),
            danger: false,
            hold: None,
            indicator: None,
            disabled: false,
            disabled_reason: None,
            icon: None,
            keep_open: false,
            when: None,
            checked: None,
            shortcut: None,
        }
    }

    /// Require an uninterrupted pointer, Enter or Space press. Short clicks never activate.
    pub fn hold_to_confirm(mut self, duration: Duration) -> Self {
        self.hold = Some(duration);
        self
    }

    /// Draw the progress of a hold-to-confirm item over its row.
    pub fn hold_indicator<E: IntoElement>(mut self, build: impl Fn(f32) -> E + 'static) -> Self {
        self.indicator = Some(Rc::new(move |progress| build(progress).into_any_element()));
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Explains why a disabled item is unavailable, on hover and to screen readers.
    pub fn disabled_reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled_reason = Some(reason.into());
        self
    }

    /// Built on every render, so an icon can follow state. Return `None` to omit it.
    pub fn icon(
        mut self,
        icon: impl Fn(&mut Window, &mut App) -> Option<AnyElement> + 'static,
    ) -> Self {
        self.icon = Some(Rc::new(icon));
        self
    }

    /// Leaves the menu open after a click.
    pub fn keep_open(mut self) -> Self {
        self.keep_open = true;
        self
    }

    /// Hides the item while this returns false.
    pub fn when(mut self, when: impl Fn(&App) -> bool + 'static) -> Self {
        self.when = Some(Rc::new(when));
        self
    }

    /// Shows a check mark while this returns true and keeps its space otherwise.
    pub fn checked(mut self, checked: impl Fn(&App) -> bool + 'static) -> Self {
        self.checked = Some(Rc::new(checked));
        self
    }

    /// A hint at the right of the row. The host binds the key.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }
}

#[derive(Clone)]
pub struct MenuSlider {
    label: SharedString,
    range: RangeInclusive<f32>,
    step: f32,
    unit: SharedString,
    value: Rc<dyn Fn(&App) -> f32>,
    on_change: OnSlide,
    when: Option<Flag>,
}

impl MenuSlider {
    pub fn new(
        label: impl Into<SharedString>,
        range: RangeInclusive<f32>,
        value: impl Fn(&App) -> f32 + 'static,
        on_change: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            range,
            step: 1.,
            unit: SharedString::default(),
            value: Rc::new(value),
            on_change: Rc::new(on_change),
            when: None,
        }
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn when(mut self, when: impl Fn(&App) -> bool + 'static) -> Self {
        self.when = Some(Rc::new(when));
        self
    }
}

#[derive(Clone)]
pub struct Submenu {
    label: SharedString,
    icon: Option<Icon>,
    entries: Rc<[MenuEntry]>,
    searchable: bool,
    disabled: bool,
}

impl Submenu {
    pub fn new(
        label: impl Into<SharedString>,
        entries: impl IntoIterator<Item = MenuEntry>,
    ) -> Self {
        Self {
            label: label.into(),
            icon: None,
            entries: entries.into_iter().collect(),

            searchable: false,
            disabled: false,
        }
    }

    pub fn icon(
        mut self,
        icon: impl Fn(&mut Window, &mut App) -> Option<AnyElement> + 'static,
    ) -> Self {
        self.icon = Some(Rc::new(icon));
        self
    }

    /// Limits the height and adds a search field.
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Clone)]
pub struct MenuButton {
    label: SharedString,
    on_click: Action,
    disabled: bool,
    icon: Option<Icon>,
}

impl MenuButton {
    pub fn new(
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            on_click: Rc::new(on_click),
            disabled: false,
            icon: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn icon(
        mut self,
        icon: impl Fn(&mut Window, &mut App) -> Option<AnyElement> + 'static,
    ) -> Self {
        self.icon = Some(Rc::new(icon));
        self
    }
}

#[derive(Clone)]
pub enum MenuEntry {
    Item(MenuItem),
    Divider,
    Slider(MenuSlider),
    Submenu(Submenu),
    /// Buttons side by side. Pressing one closes the menu.
    Buttons(Vec<MenuButton>),
    /// Host content, which may place a trigger for its own submenu.
    Custom {
        render: RenderRow,
        submenu: Option<Submenu>,
    },
}

impl MenuEntry {
    pub fn custom(
        render: impl Fn(&CustomRow, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self::Custom {
            render: Rc::new(render),
            submenu: None,
        }
    }

    /// `render` places the trigger with `CustomRow::submenu_trigger`.
    pub fn custom_with_submenu(
        submenu: Submenu,
        render: impl Fn(&CustomRow, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self::Custom {
            render: Rc::new(render),
            submenu: Some(submenu),
        }
    }

    fn visible(&self, cx: &App) -> bool {
        let when = match self {
            Self::Item(item) => &item.when,
            Self::Slider(slider) => &slider.when,
            _ => &None,
        };
        when.as_ref().is_none_or(|when| when(cx))
    }

    /// Search keeps entries without a label because it cannot judge them.
    fn matches(&self, query: &str) -> bool {
        let label = match self {
            Self::Divider => return false,
            Self::Item(item) => &item.label,
            Self::Slider(slider) => &slider.label,
            Self::Submenu(submenu) => &submenu.label,
            Self::Buttons(_) | Self::Custom { .. } => return true,
        };
        label.to_lowercase().contains(query)
    }

    fn submenu(&self) -> Option<&Submenu> {
        match self {
            Self::Submenu(submenu) => Some(submenu),
            Self::Custom { submenu, .. } => submenu.as_ref(),
            _ => None,
        }
    }
}

impl From<MenuItem> for MenuEntry {
    fn from(item: MenuItem) -> Self {
        Self::Item(item)
    }
}

impl From<MenuSlider> for MenuEntry {
    fn from(slider: MenuSlider) -> Self {
        Self::Slider(slider)
    }
}

impl From<Submenu> for MenuEntry {
    fn from(submenu: Submenu) -> Self {
        Self::Submenu(submenu)
    }
}

#[derive(Clone, Default)]
pub struct ContextMenuStyle {
    pub panel: gpui::StyleRefinement,
    pub row: gpui::StyleRefinement,
    pub hover: gpui::StyleRefinement,
    pub checked: gpui::StyleRefinement,
    pub danger: gpui::StyleRefinement,
    pub shortcut: gpui::StyleRefinement,
    pub icon: gpui::StyleRefinement,
}

#[derive(Clone)]
pub struct ContextMenuOptions {
    style: Option<Rc<ContextMenuStyle>>,
    entries: Rc<[MenuEntry]>,
    header: Option<RenderHeader>,
    min_width: Pixels,
    solid: bool,
    consume_outside_press: bool,
    occlude_backdrop: bool,
    cancel_pointer_on_keydown: bool,
    cycle_tab: bool,
    focus_first: bool,
    scroll_panel: bool,
    round_offset: bool,
    on_close: Option<Action>,
}

impl ContextMenuOptions {
    /// Move among enabled items with Tab and Shift-Tab, wrapping at the ends.
    #[must_use]
    pub fn cycle_tab(mut self) -> Self {
        self.cycle_tab = true;
        self
    }

    /// Focus the first enabled item on open. Only keyboard input shows a focus highlight.
    #[must_use]
    pub fn focus_first(mut self) -> Self {
        self.focus_first = true;
        self
    }

    /// Scroll the padded panel directly on levels without a header or search field.
    #[must_use]
    pub fn scroll_panel(mut self) -> Self {
        self.scroll_panel = true;
        self
    }

    /// Cancel pointer confirmations in every level when keyboard input resumes.
    #[must_use]
    pub fn cancel_pointer_on_keydown(mut self) -> Self {
        self.cancel_pointer_on_keydown = true;
        self
    }

    /// Keep the press that closes the menu from activating the page beneath it.
    pub fn consume_outside_press(mut self) -> Self {
        self.consume_outside_press = true;
        self
    }

    /// Round the placed panel to whole logical pixels, like GPUI's anchored element.
    #[must_use]
    pub fn round_offset(mut self) -> Self {
        self.round_offset = true;
        self
    }

    /// Block pointer hover behind the open menu and consume its dismissal press.
    #[must_use]
    pub fn occlude_backdrop(mut self) -> Self {
        self.occlude_backdrop = true;
        self.consume_outside_press()
    }

    #[must_use]
    pub fn with_style(mut self, style: ContextMenuStyle) -> Self {
        self.style = Some(Rc::new(style));
        self
    }

    pub fn new(entries: impl IntoIterator<Item = MenuEntry>) -> Self {
        Self {
            style: None,
            entries: entries.into_iter().collect(),
            header: None,
            min_width: px(MIN_WIDTH),
            solid: false,
            consume_outside_press: false,
            occlude_backdrop: false,
            cancel_pointer_on_keydown: false,
            cycle_tab: false,
            focus_first: false,
            scroll_panel: false,
            round_offset: false,
            on_close: None,
        }
    }

    /// Host content above the entries.
    pub fn header(
        mut self,
        header: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.header = Some(Rc::new(header));
        self
    }

    pub fn min_width(mut self, width: Pixels) -> Self {
        self.min_width = width;
        self
    }

    /// Uses the host surface instead of the menu tint. Submenus follow.
    pub fn solid(mut self) -> Self {
        self.solid = true;
        self
    }

    /// Runs after the menu closes for any reason.
    pub fn on_close(mut self, listener: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(listener));
        self
    }
}

/// A focusable control: its entry, then its place within a button row.
type Stop = (usize, usize);

/// The root menu or one open submenu.
struct Level {
    /// Never used again, so a press cannot end on a row that replaced the one it began on.
    id: usize,
    entries: Rc<[MenuEntry]>,
    label: SharedString,
    /// Holds focus while no control in this level does.
    focus: FocusHandle,
    search: Option<Entity<TextInput>>,
    scroll: ScrollHandle,
    /// Scroll position when this level's submenu opened.
    submenu_scroll: Point<Pixels>,
    hover: SubmenuHover,
    bounds: Option<Bounds<Pixels>>,
    triggers: HashMap<usize, Bounds<Pixels>>,
    stops: HashMap<Stop, FocusHandle>,
    holds: HashMap<usize, Entity<HoldAction>>,
    _search_changed: Option<Subscription>,
}

impl Level {
    fn new(entries: Rc<[MenuEntry]>, label: SharedString, cx: &App) -> Self {
        Self {
            id: NEXT_LEVEL.fetch_add(1, Ordering::Relaxed),
            entries,
            label,
            focus: cx.focus_handle(),
            search: None,
            scroll: ScrollHandle::new(),
            submenu_scroll: Point::default(),
            hover: SubmenuHover::default(),
            bounds: None,
            triggers: HashMap::new(),
            stops: HashMap::new(),
            holds: HashMap::new(),
            _search_changed: None,
        }
    }

    /// Where focus goes when a submenu that held it closes.
    fn resting_focus(&self, cx: &App) -> FocusHandle {
        match &self.search {
            Some(search) => search.focus_handle(cx),
            None => self.focus.clone(),
        }
    }

    fn shown(&self, cx: &App) -> Vec<usize> {
        let query = self
            .search
            .as_ref()
            .map(|input| input.read(cx).text().trim().to_lowercase())
            .unwrap_or_default();
        (0..self.entries.len())
            .filter(|&row| {
                let entry = &self.entries[row];
                entry.visible(cx) && (query.is_empty() || entry.matches(&query))
            })
            .collect()
    }

    /// Enabled controls from top to bottom.
    fn enabled_stops(&self, cx: &App) -> Vec<Stop> {
        let mut stops = Vec::new();
        for row in self.shown(cx) {
            match &self.entries[row] {
                MenuEntry::Item(item) if !item.disabled => stops.push((row, 0)),
                MenuEntry::Slider(_) => stops.push((row, 0)),
                MenuEntry::Buttons(buttons) => stops.extend(
                    (0..buttons.len())
                        .filter(|&index| !buttons[index].disabled)
                        .map(|index| (row, index)),
                ),
                entry if entry.submenu().is_some_and(|submenu| !submenu.disabled) => {
                    stops.push((row, 0));
                }
                _ => {}
            }
        }
        stops
    }
}

fn search_name(label: &str) -> String {
    format!("Search {label}")
}

/// Render this entity inside the root view. It draws only while open.
pub struct ContextMenu {
    layer: Layer,
    focus: FocusHandle,
    options: ContextMenuOptions,
    position: Point<Pixels>,
    anchor: Option<(Bounds<Pixels>, Placement)>,
    levels: Vec<Level>,
    timer: Option<Task<()>>,
    /// The control that the last touch began on, with the id of its level and the appearance of the
    /// menu that it belongs to.
    touched: Option<(usize, Stop, usize)>,
    _subscriptions: Vec<Subscription>,
}

impl ContextMenu {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::from(watch_escape(cx));
        subscriptions.push(watch_release(cx));
        let weak = cx.weak_entity();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            let Some(arrow) = crate::layer::tab_arrow(&event.keystroke) else {
                return;
            };
            if let Some(menu) = weak.upgrade() {
                let current = menu.read(cx);
                if current.options.cycle_tab
                    && current.layer.is_in(window)
                    && current.layer.owner().is_top()
                    && current.focus.contains_focused(window, cx)
                    && !window.default_prevented()
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    menu.update(cx, |menu, cx| menu.navigate(arrow, window, cx));
                }
            }
        }));
        let focus = cx.focus_handle();
        Self {
            layer: Layer::new(LayerKind::Panel, window, cx).with_scopes(&[&focus]),
            focus,
            options: ContextMenuOptions::new([]),
            position: Point::default(),
            anchor: None,
            levels: Vec::new(),
            timer: None,
            touched: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn is_open(&self) -> bool {
        self.layer.is_open()
    }

    /// Opens at a window position, or replaces the entries and position of an open menu.
    pub fn open(
        &mut self,
        position: Point<Pixels>,
        options: ContextMenuOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.levels = vec![Level::new(options.entries.clone(), "".into(), cx)];
        self.options = options;
        self.position = position;
        self.anchor = None;
        self.timer = None;
        self.layer.open(window, cx);
        self.layer.focus(&self.focus, window, cx);
        if self.options.focus_first {
            // Visibility predicates may read the view currently opening this menu.
            let id = self.levels[0].id;
            cx.defer_in(window, move |menu, window, cx| {
                if let Some(root) = menu.levels.first().filter(|root| root.id == id)
                    && menu.focus.is_focused(window)
                    && let Some(stop) = root.enabled_stops(cx).first()
                {
                    menu.focus_stop(0, *stop, window, cx);
                }
            });
        }
        cx.notify();
    }

    /// Open against the trigger's window bounds. Vertical placements flip when space runs out.
    pub fn open_anchored(
        &mut self,
        anchor: Bounds<Pixels>,
        placement: Placement,
        options: ContextMenuOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(anchor.origin, options, window, cx);
        self.anchor = Some((anchor, placement));
    }

    /// Moves an open menu. Its submenus close.
    pub fn move_to(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.anchor.take().is_some() || self.position != position {
            self.position = position;
            if let Some(focus) = self.set_submenu(0, None, window, cx) {
                window.focus(&focus, cx);
            }
            cx.notify();
        }
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        self.levels.clear();
        self.timer = None;
        self.layer.close(window, cx);
        self.layer.restore_focus(window, cx);
        // Host callbacks may own this menu, so a closed one must not keep them.
        let options = std::mem::replace(&mut self.options, ContextMenuOptions::new([]));
        if let Some(on_close) = options.on_close {
            window.defer(cx, move |window, cx| on_close(window, cx));
        }
        cx.notify();
    }

    fn stop(&mut self, level: usize, stop: Stop, cx: &mut Context<Self>) -> Option<FocusHandle> {
        let level = self.levels.get_mut(level)?;
        let handle = level.stops.entry(stop);
        Some(
            handle
                .or_insert_with(|| cx.focus_handle().tab_stop(true))
                .clone(),
        )
    }

    #[must_use = "focus the returned handle"]
    fn set_submenu(
        &mut self,
        level: usize,
        row: Option<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<FocusHandle> {
        self.levels.get_mut(level)?.hover.set(row);
        self.sync_levels(level, window, cx)
    }

    /// Rebuilds the levels below `level` when its open submenu has changed. Returns where focus
    /// must go: into a new search field, or back to `level` from a submenu that closed.
    #[must_use = "focus the returned handle"]
    fn sync_levels(
        &mut self,
        level: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<FocusHandle> {
        let menu = self.levels.get(level)?;
        let submenu = menu
            .hover
            .active()
            .and_then(|row| menu.entries.get(row)?.submenu().cloned());
        let current = self.levels.get(level + 1).map(|child| &child.entries);
        let unchanged = match (&submenu, current) {
            (Some(submenu), Some(current)) => Rc::ptr_eq(&submenu.entries, current),
            (None, None) => true,
            _ => false,
        };
        if unchanged {
            return None;
        }
        let held_focus = self.focused_level(window, cx) > level;
        let mut focus = held_focus.then(|| self.levels[level].resting_focus(cx));
        self.levels.truncate(level + 1);
        if let Some(submenu) = submenu {
            let offset = self.levels[level].scroll.offset();
            self.levels[level].submenu_scroll = offset;
            let mut child = Level::new(submenu.entries, submenu.label, cx);
            if submenu.searchable {
                let name = search_name(&child.label);
                let input = cx.new(|cx| {
                    let input = TextInput::new("", cx).placeholder("Search…");
                    input.aria_label(name)
                });
                focus = Some(input.focus_handle(cx));
                child._search_changed = Some(cx.observe(&input, |_, _, cx| cx.notify()));
                child.search = Some(input);
            }
            self.levels.push(child);
        }
        cx.notify();
        focus
    }

    fn open_submenu(
        &mut self,
        level: usize,
        row: usize,
        keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = self.set_submenu(level, Some(row), window, cx);
        let Some(child) = self.levels.get(level + 1) else {
            return;
        };
        if let Some(search) = &child.search {
            let focus = search.focus_handle(cx);
            window.focus(&focus, cx);
        } else if keyboard && let Some(&first) = child.enabled_stops(cx).first() {
            self.focus_stop(level + 1, first, window, cx);
        } else if let Some(focus) = focus {
            window.focus(&focus, cx);
        }
    }

    fn focus_stop(
        &mut self,
        level: usize,
        stop: Stop,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(focus) = self.stop(level, stop, cx) {
            window.focus(&focus, cx);
            let shown = self.levels[level].shown(cx);
            if let Some(item) = shown.iter().position(|row| *row == stop.0) {
                self.levels[level].scroll.scroll_to_item(item);
            }
            cx.notify();
        }
    }

    fn pointer_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layer.is_inert(cx) {
            return;
        }
        let point = event.position;
        let owned = self.layer.is_uncovered(point, cx);
        let over = self
            .levels
            .iter()
            .rposition(|level| owned && level.bounds.is_some_and(|b| b.contains(&point)));
        let now = cx.background_executor().now();
        for index in 0..self.levels.len() {
            let Some(level) = self.levels.get(index) else {
                break;
            };
            let enabled = level.enabled_stops(cx);
            let trigger = level
                .triggers
                .iter()
                .find(|(row, bounds)| {
                    over == Some(index) && bounds.contains(&point) && enabled.contains(&(**row, 0))
                })
                .map(|(row, _)| *row);
            let flyout = self.levels.get(index + 1).and_then(|child| child.bounds);
            let sample = PointerSample {
                position: (point.x.into(), point.y.into()),
                trigger,
                over_menu: over == Some(index),
                over_flyout: over.is_some_and(|over| over > index),
                flyout: flyout.map(rect),
                now,
            };
            self.levels[index].hover.pointer_moved(sample);
            if let Some(focus) = self.sync_levels(index, window, cx) {
                window.focus(&focus, cx);
            }
        }
        self.schedule_aim(window, cx);
    }

    /// Wakes when the pointer has rested too long on the way to a submenu.
    fn schedule_aim(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let deadline = self
            .levels
            .iter()
            .filter_map(|level| level.hover.deadline())
            .min();
        self.timer = deadline.map(|deadline| {
            let wait = deadline.saturating_duration_since(cx.background_executor().now());
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(wait).await;
                this.update_in(cx, |this, window, cx| {
                    if this.layer.is_inert(cx) {
                        // Submenus stay as they were when the dialog opened.
                        for level in &mut this.levels {
                            level.hover.set(level.hover.active());
                        }
                        return;
                    }
                    let now = cx.background_executor().now();
                    for index in 0..this.levels.len() {
                        if let Some(level) = this.levels.get_mut(index) {
                            level.hover.tick(now);
                        }
                        if let Some(focus) = this.sync_levels(index, window, cx) {
                            window.focus(&focus, cx);
                        }
                    }
                    this.schedule_aim(window, cx);
                })
                .ok();
            })
        });
    }

    /// The deepest level that holds focus, or the root menu.
    fn focused_level(&self, window: &Window, cx: &App) -> usize {
        self.levels
            .iter()
            .rposition(|level| {
                level.focus.contains_focused(window, cx)
                    || level.stops.values().any(|focus| focus.is_focused(window))
                    || level
                        .search
                        .as_ref()
                        .is_some_and(|input| input.focus_handle(cx).is_focused(window))
            })
            .unwrap_or_default()
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        self.navigate(event.keystroke.key.as_str(), window, cx);
    }

    fn navigate(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.focused_level(window, cx);
        let Some(level) = self.levels.get(index) else {
            return;
        };
        let stops = level.enabled_stops(cx);
        let current = stops.iter().position(|stop| {
            level
                .stops
                .get(stop)
                .is_some_and(|focus| focus.is_focused(window))
        });
        let searching = level
            .search
            .as_ref()
            .is_some_and(|input| input.focus_handle(cx).is_focused(window));
        let last = stops.len().checked_sub(1);
        let next = match key {
            "down" => current.map_or(Some(0), |at| Some((at + 1) % stops.len())),
            "up" => current.map_or(last, |at| at.checked_sub(1).or(last)),
            "home" if !searching => Some(0),
            "end" if !searching => last,
            "right" if !searching => {
                let row = current.map(|at| stops[at].0);
                let opens = row.filter(|row| level.entries[*row].submenu().is_some());
                if let Some(row) = opens {
                    self.open_submenu(index, row, true, window, cx);
                    cx.stop_propagation();
                }
                return;
            }
            "left" if !searching && index > 0 => {
                let parent = index - 1;
                let row = self.levels[parent].hover.active();
                let focus = self.set_submenu(parent, None, window, cx);
                if let Some(row) = row {
                    self.focus_stop(parent, (row, 0), window, cx);
                } else if let Some(focus) = focus {
                    window.focus(&focus, cx);
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(stop) = next.and_then(|next| stops.get(next)) {
            self.focus_stop(index, *stop, window, cx);
        }
    }

    /// Whether a click began on the control it ends on, with the left button. GPUI sends the press
    /// of a tap only once the touch ends, when another control may be under it.
    fn takes_click(
        &mut self,
        level: usize,
        stop: Stop,
        click: &ClickEvent,
        window: &Window,
    ) -> bool {
        let began = Some((level, stop, self.layer.appearance()));
        let touched = self.touched.take();
        let tapped = window.last_input_was_touch() && !matches!(click, ClickEvent::Keyboard(_));
        click.standard_click() && (!tapped || touched == began)
    }

    fn activate(
        this: &Entity<Self>,
        action: &Action,
        keep: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        action(window, cx);
        this.update(cx, |menu, cx| {
            if keep {
                cx.notify();
            } else {
                menu.close(window, cx);
            }
        });
    }
}

impl Focusable for ContextMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Overlay for ContextMenu {
    fn layer(&self) -> &Layer {
        &self.layer
    }

    fn focus_scopes(&self) -> Vec<FocusHandle> {
        vec![self.focus.clone()]
    }

    fn escape(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        this.update(cx, |menu, cx| menu.close(window, cx));
    }

    fn close_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
    }
}

/// Lets host content open a submenu from inside a custom row.
pub struct CustomRow {
    look: RowLook,
    menu: WeakEntity<ContextMenu>,
    level: usize,
    row: usize,
    submenu: Option<Submenu>,
    open: bool,
    focus: Option<FocusHandle>,
}

impl CustomRow {
    /// Wraps `content` in the row's submenu trigger. Use it at most once per row.
    pub fn submenu_trigger(&self, content: impl IntoElement) -> AnyElement {
        let (Some(submenu), Some(focus)) = (&self.submenu, &self.focus) else {
            return content.into_any_element();
        };
        submenu_trigger(
            self.menu.clone(),
            self.level,
            self.row,
            submenu,
            self.open,
            focus,
            self.look.clone(),
        )
        .child(content)
        .into_any_element()
    }
}

#[derive(Clone)]
struct RowLook {
    palette: GlassMenuPalette,
    style: Option<Rc<ContextMenuStyle>>,
    keyboard_focus_only: bool,
}

fn row_base(
    id: impl Into<ElementId>,
    disabled: bool,
    RowLook {
        palette,
        style,
        keyboard_focus_only,
    }: RowLook,
) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .gap_2()
        .px(px(ROW_PADDING_X))
        .py(px(ROW_PADDING_Y))
        .host_style(style.as_ref().map(|s| &s.row))
        .report_disabled(disabled)
        .map(|row| {
            if disabled {
                row.opacity(DISABLED_OPACITY)
            } else {
                let highlight = move |s: gpui::StyleRefinement| {
                    s.bg(palette.surface_raised)
                        .host_style(style.as_ref().map(|s| &s.hover))
                };
                let row = row.cursor_pointer().hover(highlight.clone());
                if keyboard_focus_only {
                    row.focus_visible(highlight)
                } else {
                    row.focus(highlight)
                }
            }
        })
}

/// Notes touches that begin on the control around it.
fn note_touch(menu: WeakEntity<ContextMenu>, level: usize, stop: Stop) -> impl IntoElement {
    watch_touch(move |inside, _, cx| {
        menu.update(cx, |menu, _| {
            let level = menu.levels.get(level).filter(|_| inside);
            let appearance = menu.layer.appearance();
            menu.touched = level.map(|level| (level.id, stop, appearance));
        })
        .ok();
    })
}

fn submenu_trigger(
    menu: WeakEntity<ContextMenu>,
    level: usize,
    row: usize,
    submenu: &Submenu,
    open: bool,
    focus: &FocusHandle,
    look: RowLook,
) -> Stateful<gpui::Div> {
    let measured = menu.clone();
    let palette = look.palette;
    let stop = (row, 0);
    row_base(("submenu", row), submenu.disabled, look)
        .role(Role::MenuItem)
        .aria_label(submenu.label.clone())
        .aria_expanded(open)
        .when(open, |trigger| trigger.bg(palette.surface_raised))
        .when(!submenu.disabled, |trigger| {
            trigger
                .track_focus(focus)
                .child(note_touch(menu.clone(), level, stop))
                .on_click(move |event: &ClickEvent, window, cx| {
                    // Opening a submenu is not a click on the host row around it.
                    cx.stop_propagation();
                    let keyboard = matches!(event, ClickEvent::Keyboard(_));
                    menu.update(cx, |menu, cx| {
                        let id = menu.levels.get(level).map(|level| level.id);
                        if !id.is_some_and(|id| menu.takes_click(id, stop, event, window)) {
                            return;
                        }
                        menu.open_submenu(level, row, keyboard, window, cx);
                    })
                    .ok();
                })
        })
        .child(overlay_probe(move |bounds, _, cx| {
            measured
                .update(cx, |menu, _| {
                    if let Some(level) = menu.levels.get_mut(level) {
                        level.triggers.insert(row, bounds);
                    }
                })
                .ok();
        }))
}

fn icon_slot(icon: AnyElement, style: Option<&ContextMenuStyle>) -> impl IntoElement {
    div()
        .flex_none()
        .w(px(ICON_WIDTH))
        .host_style(style.map(|s| &s.icon))
        .flex()
        .justify_center()
        .child(icon)
}

impl ContextMenu {
    fn palette(&self, window: &Window, cx: &App) -> GlassMenuPalette {
        if self.options.solid {
            host_palette(window, cx)
        } else {
            menu_palette(window, cx)
        }
    }

    fn item_hold(
        &mut self,
        level: usize,
        row: usize,
        item: &MenuItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<HoldAction>> {
        let duration = item.hold.filter(|_| !item.disabled)?;
        let menu = cx.weak_entity();
        let id = self.levels[level].id;
        let hold = self.levels[level].holds.entry(row).or_insert_with(|| {
            let action = item.on_click.clone();
            let keep = item.keep_open;
            let hold = cx.new(|cx| {
                let hold =
                    HoldAction::new(HoldConfig::new(duration), window, cx, move |window, cx| {
                        let Some(menu) = menu.upgrade() else { return };
                        let state = menu.read(cx);
                        if state.levels.get(level).is_some_and(|current| {
                            current.id == id && current.enabled_stops(cx).contains(&(row, 0))
                        }) && !state.layer.is_covered(window, cx)
                            && !state.layer.is_superseded(window, cx)
                        {
                            Self::activate(&menu, &action, keep, window, cx);
                        }
                    });
                if self.options.cancel_pointer_on_keydown {
                    hold.cancel_pointer_on_keydown()
                } else {
                    hold
                }
            });
            cx.observe(&hold, |_, _, cx| cx.notify()).detach();
            hold
        });
        Some(hold.clone())
    }

    fn render_entry(
        &mut self,
        level: usize,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette(window, cx);
        let this = cx.entity();
        let style = self.options.style.clone();
        let look = RowLook {
            palette,
            style: style.clone(),
            keyboard_focus_only: self.options.focus_first,
        };
        let entry = self.levels[level].entries[row].clone();
        let open = self.levels[level].hover.active() == Some(row);
        let id = self.levels[level].id;
        match entry {
            MenuEntry::Divider => div()
                .my_1()
                .h(px(1.))
                .flex_none()
                .bg(palette.border)
                .into_any_element(),
            MenuEntry::Item(item) => {
                let danger = readable(theme(window, cx).red, palette.chrome_bg);
                let icon = item.icon.as_ref().and_then(|icon| icon(window, cx));
                let checked = item.checked.as_ref().map(|checked| checked(cx));
                let focus = self.stop(level, (row, 0), cx);
                let reason = item.disabled_reason.clone().filter(|_| item.disabled);
                let label = item.label.clone();
                let selector = label.clone();
                let (action, keep) = (item.on_click.clone(), item.keep_open);
                let item_danger = item.danger;
                let indicator = item.indicator.clone();
                let hold = self.item_hold(level, row, &item, window, cx);
                let content = row_base(("item", row), item.disabled, look)
                    .debug_selector(move || format!("menu-{selector}"))
                    .role(if checked.is_some() {
                        Role::MenuItemCheckBox
                    } else {
                        Role::MenuItem
                    })
                    .aria_label(label.clone())
                    .when_some(checked, |item, checked| item.aria_toggled(checked.into()))
                    .when_some(item.shortcut.clone(), |item, keys| {
                        item.aria_keyshortcuts(keys)
                    })
                    .when_some(reason.clone(), |item, reason| item.aria_description(reason))
                    .when(checked == Some(true), |item| {
                        item.host_style(style.as_ref().map(|s| &s.checked))
                    })
                    .when(item.danger, |item| {
                        item.text_color(danger)
                            .host_style(style.as_ref().map(|s| &s.danger))
                    })
                    .when(!item.disabled, |item| {
                        item.when_some(focus, |item, focus| item.track_focus(&focus))
                            .map(|item| {
                                if let Some(hold) = hold {
                                    let progress = hold.read(cx).progress();
                                    let color = if item_danger {
                                        danger
                                    } else {
                                        theme(window, cx).accent.into()
                                    };
                                    return HoldAction::target(
                                        &hold,
                                        item.aria_description("Hold to confirm").child(
                                            indicator.map_or_else(
                                                || {
                                                    hold_indicator(progress, color)
                                                        .shape(HoldShape::Rect)
                                                        .into_any_element()
                                                },
                                                |build| build(progress),
                                            ),
                                        ),
                                    );
                                }
                                item.child(note_touch(this.downgrade(), level, (row, 0)))
                                    .on_click(move |click: &ClickEvent, window, cx| {
                                        let takes = this.update(cx, |menu, _| {
                                            menu.takes_click(id, (row, 0), click, window)
                                        });
                                        if !takes {
                                            return;
                                        }
                                        Self::activate(&this, &action, keep, window, cx);
                                    })
                            })
                    })
                    .children(icon.map(|icon| icon_slot(icon, style.as_deref())))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .children(item.shortcut.clone().map(|keys| {
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(palette.text_muted)
                            .host_style(style.as_ref().map(|s| &s.shortcut))
                            .child(keys)
                    }))
                    .children(checked.map(|checked| {
                        div()
                            .flex_none()
                            .w(px(CHECK_WIDTH))
                            .when(checked, |slot| slot.child("✓"))
                    }));
                match reason {
                    Some(reason) => content
                        .tooltip(native_tooltip(move |_, cx| {
                            cx.new(|_| Reason(reason.clone())).into()
                        }))
                        .into_any_element(),
                    None => content.into_any_element(),
                }
            }
            MenuEntry::Slider(item) => {
                let value = (item.value)(cx);
                let focus = self
                    .stop(level, (row, 0), cx)
                    .unwrap_or_else(|| cx.focus_handle());
                let menu_focus = self.focus.clone();
                let on_change = item.on_change.clone();
                let control = slider(
                    ("control", row),
                    item.label.clone(),
                    value,
                    item.range.clone(),
                    move |value, window, cx| {
                        on_change(value, window, cx);
                        this.update(cx, |_, cx| cx.notify());
                    },
                )
                .step(item.step)
                .without_vertical_keys()
                .track_focus(&focus);
                let selector = item.label.clone();
                div()
                    .id(("slider", row))
                    .debug_selector(move || format!("menu-{selector}"))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px(px(ROW_PADDING_X))
                    .py(px(ROW_PADDING_Y))
                    .host_style(style.as_ref().map(|s| &s.row))
                    // Arrow keys adjust the slider under the pointer without a click.
                    .on_hover(move |hovered, window, cx| {
                        if *hovered {
                            window.focus(&focus, cx);
                        } else if focus.is_focused(window) && !window.last_input_was_keyboard() {
                            // GPUI also ends hover on a key press, with the pointer still here.
                            window.focus(&menu_focus, cx);
                        }
                    })
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_4()
                            .child(item.label.clone())
                            .child(
                                div()
                                    .text_color(palette.text_secondary)
                                    .child(format!("{value}{}", item.unit)),
                            ),
                    )
                    .child(control)
                    .into_any_element()
            }
            MenuEntry::Submenu(submenu) => {
                let Some(focus) = self.stop(level, (row, 0), cx) else {
                    return div().into_any_element();
                };
                let icon = submenu.icon.as_ref().and_then(|icon| icon(window, cx));
                let selector = submenu.label.clone();
                submenu_trigger(this.downgrade(), level, row, &submenu, open, &focus, look)
                    .debug_selector(move || format!("menu-{selector}"))
                    .children(icon.map(|icon| icon_slot(icon, style.as_deref())))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(submenu.label.clone()),
                    )
                    .child(div().flex_none().text_color(palette.text_muted).child("›"))
                    .into_any_element()
            }
            MenuEntry::Buttons(buttons) => {
                let buttons: Vec<_> = buttons
                    .into_iter()
                    .enumerate()
                    .map(|(index, button)| {
                        let focus = self.stop(level, (row, index), cx);
                        let icon = button.icon.as_ref().and_then(|icon| icon(window, cx));
                        let (this, action) = (this.clone(), button.on_click.clone());
                        let selector = button.label.clone();
                        row_base(("button", index), button.disabled, look.clone())
                            .debug_selector(move || format!("menu-{selector}"))
                            .role(Role::MenuItem)
                            .aria_label(button.label.clone())
                            .flex_1()
                            .justify_center()
                            .rounded_sm()
                            .border_1()
                            .border_color(palette.border)
                            .when(!button.disabled, |item| {
                                item.when_some(focus, |item, focus| item.track_focus(&focus))
                                    .child(note_touch(this.downgrade(), level, (row, index)))
                                    .on_click(move |click: &ClickEvent, window, cx| {
                                        let takes = this.update(cx, |menu, _| {
                                            menu.takes_click(id, (row, index), click, window)
                                        });
                                        if !takes {
                                            return;
                                        }
                                        Self::activate(&this, &action, false, window, cx);
                                    })
                            })
                            .children(icon.map(|icon| icon_slot(icon, style.as_deref())))
                            .child(button.label)
                    })
                    .collect();
                div()
                    .id(("buttons", row))
                    .flex()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .children(buttons)
                    .into_any_element()
            }
            MenuEntry::Custom { render, submenu } => {
                let focus = submenu
                    .as_ref()
                    .and_then(|_| self.stop(level, (row, 0), cx));
                let custom = CustomRow {
                    look,
                    menu: this.downgrade(),
                    level,
                    row,
                    submenu,
                    open,
                    focus,
                };
                div()
                    .id(("custom", row))
                    .child(render(&custom, window, cx))
                    .into_any_element()
            }
        }
    }

    fn render_level(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette(window, cx);
        let bounds = floating_bounds(window, cx);
        let rows = self.levels[index].shown(cx);
        self.levels[index].triggers.clear();
        let entries: Vec<_> = rows
            .into_iter()
            .map(|row| self.render_entry(index, row, window, cx))
            .collect();
        let level = &self.levels[index];
        let search = level.search.clone();
        let empty = entries.is_empty() && search.is_some();
        let header = self
            .options
            .header
            .clone()
            .filter(|_| index == 0)
            .map(|header| header(window, cx));

        let list = glass_menu(("menu", index))
            .scroll_panel(self.options.scroll_panel)
            .surface_style(
                self.options
                    .style
                    .as_ref()
                    .map(|s| Box::new(s.panel.clone())),
            )
            .when(self.options.solid, |menu| menu.plain())
            .track_scroll(&self.levels[index].scroll)
            .when_some(header, |menu, header| menu.title_element(header))
            .when_some(search, |menu, search| {
                menu.pinned(
                    div()
                        .id("search")
                        .role(Role::Search)
                        .aria_label(search_name(&level.label))
                        .p_2()
                        .bg(palette.chrome_bg)
                        .child(search),
                )
            })
            .children(entries)
            .when(empty, |menu| {
                menu.child(
                    div()
                        .px(px(ROW_PADDING_X))
                        .py(px(ROW_PADDING_Y))
                        .text_color(palette.text_muted)
                        .child("No matches"),
                )
            });
        let max_height =
            submenu_max_height(rect(bounds), MARGIN, self.levels[index].search.is_some());
        let (this, pressed) = (cx.entity(), cx.weak_entity());
        let menu = cx.weak_entity();
        let panel = div()
            .id(("level", level.id))
            .debug_selector(move || format!("menu-level-{index}"))
            .track_focus(&level.focus)
            .role(Role::Menu)
            .flex()
            .flex_col()
            .min_w(self.options.min_width)
            .max_w((bounds.size.width - px(MARGIN * 2.)).max(px(0.)))
            .max_h(px(max_height))
            .relative()
            .child(list)
            // Also forgets the last touch where no row that could act is left to do so.
            .child(watch_touch(move |inside, _, cx| {
                if !inside {
                    menu.update(cx, |menu, _| menu.touched = None).ok();
                }
            }));

        let position_at = self.position;
        let anchor = self.anchor;
        let level_panel = floating(&self.layer, panel, move |measured, window, cx| {
            let bounds = rect(floating_bounds(window, cx));
            let size = extent(measured);
            this.update(cx, |menu, _| {
                let origin = if index == 0 {
                    if let Some((anchor, placement)) = anchor {
                        PopoverPlacement {
                            placement,
                            margin: MARGIN,
                            flips: true,
                            ..Default::default()
                        }
                        .place(rect(anchor), None, size, bounds)
                    } else {
                        place_at_point(
                            (position_at.x.into(), position_at.y.into()),
                            size,
                            bounds,
                            MARGIN,
                        )
                    }
                } else {
                    let parent = menu.levels.get(index - 1)?;
                    let trigger = parent.triggers.get(&parent.hover.active()?)?;
                    let parent = rect(parent.bounds?);
                    place_submenu(trigger.top().into(), parent, size, bounds, MARGIN)
                };
                let origin = menu_position(origin, menu.options.round_offset);
                menu.levels.get_mut(index)?.bounds = Some(Bounds::new(origin, measured));
                Some(origin)
            })
        });
        let level_panel = level_panel.part(index);
        if index > 0 {
            return level_panel.into_any_element();
        }
        level_panel
            .occlude_backdrop(self.options.occlude_backdrop)
            .on_outside_press(move |event, window, cx| {
                pressed
                    .update(cx, |menu, cx| {
                        if menu.options.consume_outside_press {
                            menu.layer.consume_press(event.position, window, cx);
                        }
                        menu.close(window, cx)
                    })
                    .ok();
            })
            .into_any_element()
    }
}

struct Reason(SharedString);

impl Render for Reason {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme(window, cx);
        div()
            .debug_selector(|| "menu-reason".into())
            .px_2()
            .py_1()
            .rounded_sm()
            .border_1()
            .border_color(palette.border)
            .bg(palette.surface)
            .text_color(palette.text)
            .text_xs()
            .child(self.0.clone())
    }
}

impl Render for ContextMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.layer.place_in_tree(None, window, cx);
        if !self.is_open() {
            return div().absolute().into_any_element();
        }
        // A flyout beside a row that has scrolled away would point at the wrong entry.
        let scrolled = self.levels.iter().position(|level| {
            level.hover.active().is_some() && level.scroll.offset() != level.submenu_scroll
        });
        if let Some(level) = scrolled
            && let Some(focus) = self.set_submenu(level, None, window, cx)
        {
            // Focus cannot change while drawing.
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        // Search or a host callback may hide the row that a submenu belongs to.
        let orphaned = self.levels.iter().position(|level| {
            let row = level.hover.active();
            row.is_some_and(|row| !level.shown(cx).contains(&row))
        });
        if let Some(level) = orphaned
            && let Some(focus) = self.set_submenu(level, None, window, cx)
        {
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        // A control that a host callback hid or disabled can no longer hold focus.
        let stranded = self.levels.iter().find(|level| {
            let enabled = level.enabled_stops(cx);
            let mut stops = level.stops.iter();
            stops.any(|(stop, focus)| focus.is_focused(window) && !enabled.contains(stop))
        });
        if let Some(focus) = stranded.map(|level| level.resting_focus(cx)) {
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        let levels: Vec<_> = (0..self.levels.len())
            .map(|index| self.render_level(index, window, cx))
            .collect();
        let this = cx.entity();
        let watch = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        this.update(cx, |menu, cx| menu.pointer_moved(event, window, cx));
                    }
                });
            },
        )
        .absolute();
        // Deferred levels keep this node as their parent, so focus in any of them is inside it.
        div()
            .absolute()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|menu, event, window, cx| {
                menu.key_down(event, window, cx);
            }))
            .children(levels)
            .child(watch)
            .into_any_element()
    }
}
