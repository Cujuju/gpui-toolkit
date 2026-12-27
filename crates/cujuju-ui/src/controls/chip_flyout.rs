//! A button that opens a panel of filter chips, with search, tabs and a pinned active list.

use super::{
    panel_focus::PanelFocus,
    presence::Presence,
    support::{
        Action, DISABLED_OPACITY, FocusWatch, Language, On, OnRef, TextDirection, focus_group,
        focus_ring, reveal, row,
    },
    tri_state_chip::{ChipIndicator, TriStateChip, tri_state_chip},
};
use crate::{
    a11y::A11yDisabledExt,
    glass::glass_menu,
    hooks::FocusScrollExt,
    input::TextInput,
    popover::{Placement, PopoverState, anchored_popover, popover_anchor},
    theme::theme,
};
use cujuju_core::{
    TriState, TriStateSelection,
    chips::{ActiveOrder, ChipMode, ChipOption, group_chips_for_language},
    list::{ListMove, move_in_list},
};
use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, Entity, FocusHandle, Focusable, FontWeight,
    KeyDownEvent, Pixels, Rgba, Role, ScrollHandle, SharedString, Stateful, Subscription,
    WeakEntity, Window, canvas, div, prelude::*, px,
};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

const CONTROL_HEIGHT: f32 = 28.;
const RADIUS: f32 = 6.;
const SMALL_RADIUS: f32 = 4.;
const TRIGGER_PADDING: f32 = 12.;
const TRIGGER_GAP: f32 = 6.;
const HOVER_LIFT: f32 = 0.07;
const OPEN_TINT: f32 = 0.14;
const FONT_SIZE: f32 = 13.;
const TITLE_FONT_SIZE: f32 = 15.;
const SMALL_FONT_SIZE: f32 = 11.;
const BADGE_FONT_SIZE: f32 = 10.;
const BADGE_TINT: f32 = 0.2;
const PANEL_MIN_WIDTH: f32 = 280.;
const PANEL_MAX_WIDTH: f32 = 480.;
const PANEL_MAX_HEIGHT: f32 = 0.6;
const HEADER_PADDING_X: f32 = 14.;
const HEADER_PADDING_Y: f32 = 10.;
const BODY_PADDING_X: f32 = 14.;
const BODY_PADDING_Y: f32 = 12.;
const GAP: f32 = 4.;
const GROUP_GAP: f32 = 8.;
const FIELD_PADDING: f32 = 10.;
const FIND_WIDTH: f32 = 0.4;
/// Room for two rows of chips. Short windows give the active list less.
const ACTIVE_HEIGHT: f32 = 62.;
const ACTIVE_MAX_SHARE: f32 = 0.12;
const ACTIVE_MIN_HEIGHT: f32 = 32.;
const CATALOG_MIN_HEIGHT: f32 = 32.;
const TIGHT_CHIP_PADDING: f32 = 7.;
/// Outweighs the chips on the last row, so they keep their natural width.
const LAST_ROW_SPACER: f32 = 10_000.;
const TAB_PADDING_X: f32 = 10.;
const TAB_PADDING_Y: f32 = 5.;
const TAB_RULE: f32 = 2.;
/// The next page starts loading this far before the end of the list shows.
const LOAD_AHEAD: f32 = 120.;

type OnText = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type Slot = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

struct ChipState {
    popover: Entity<PopoverState>,
    presence: Presence,
    /// Present from the second render on.
    mounted: bool,
    /// Values that lead their groups. Fixed while the panel is open.
    leading: HashSet<String>,
    order: ActiveOrder,
    /// The active chips as last shown, for finding a removed chip's neighbor.
    visible: Vec<String>,
    active_focus: HashMap<String, FocusHandle>,
    active_list_focus: FocusHandle,
    active_scroll: ScrollHandle,
    /// The active chip that Tab returns to.
    active_stop: Option<String>,
    catalog_focus: HashMap<String, FocusHandle>,
    catalog_scroll: ScrollHandle,
    body_scroll: ScrollHandle,
    slot_focus: FocusHandle,
    more_focus: FocusHandle,
    watch: FocusWatch,
    held: PanelFocus,
    tab_scroll: ScrollHandle,
    tab_focus: HashMap<SharedString, FocusHandle>,
    find: Entity<TextInput>,
    search: Entity<TextInput>,
    /// The text in the search field.
    search_text: String,
    /// The text the owner supplied last. The field follows it only when it changes.
    owner_text: String,
    on_search: Option<OnText>,
    /// Whether nearing the end may ask for another page.
    load_armed: bool,
    loaded: usize,
    _inputs: [Subscription; 2],
}

impl ChipState {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let find = cx.new(|cx| {
            TextInput::new("", cx)
                .plain()
                .placeholder("Find active…")
                .aria_label("Find active options")
        });
        let search = cx.new(|cx| TextInput::new("", cx).plain());
        let inputs = [
            cx.observe(&find, |this, _, cx| {
                this.active_scroll.scroll_to_top_of_item(0);
                cx.notify();
            }),
            cx.observe_in(&search, window, |this, search, window, cx| {
                let text = search.read(cx).text();
                if this.search_text == text {
                    return;
                }
                this.search_text = text.to_owned();
                if let Some(on_search) = this.on_search.clone() {
                    let text = this.search_text.clone();
                    window.defer(cx, move |window, cx| on_search(&text, window, cx));
                }
            }),
        ];
        let popover = cx.new(|cx| PopoverState::new(window, cx));
        Self {
            held: PanelFocus::new(&popover),
            popover,
            presence: Presence::default(),
            mounted: false,
            leading: HashSet::new(),
            order: ActiveOrder::default(),
            visible: Vec::new(),
            active_focus: HashMap::new(),
            active_list_focus: cx.focus_handle(),
            active_scroll: ScrollHandle::new(),
            active_stop: None,
            catalog_focus: HashMap::new(),
            catalog_scroll: ScrollHandle::new(),
            body_scroll: ScrollHandle::new(),
            slot_focus: cx.focus_handle(),
            more_focus: cx.focus_handle(),
            watch: FocusWatch::default(),
            tab_scroll: ScrollHandle::new(),
            tab_focus: HashMap::new(),
            find,
            search,
            search_text: String::new(),
            owner_text: String::new(),
            on_search: None,
            load_armed: true,
            loaded: 0,
            _inputs: inputs,
        }
    }
}

/// A slice of the catalog. The owner supplies the options of the active one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChipTab {
    pub id: SharedString,
    pub label: SharedString,
}

impl ChipTab {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

#[derive(IntoElement)]
pub struct ChipFlyout {
    id: ElementId,
    label: SharedString,
    title: Option<SharedString>,
    selection: Rc<TriStateSelection>,
    options: Vec<ChipOption>,
    on_change: On<TriStateSelection>,
    mode: ChipMode,
    sort: bool,
    disabled: bool,
    align_end: bool,
    widths: (f32, f32),
    open: Option<bool>,
    on_open_change: Option<On<bool>>,
    show_active: bool,
    selected_options: Vec<ChipOption>,
    search: Option<(String, OnText)>,
    loading: bool,
    on_load_more: Option<Action>,
    tabs: Vec<ChipTab>,
    active_tab: Option<SharedString>,
    on_tab_change: Option<OnRef<SharedString>>,
    top_slot: Option<Slot>,
}

pub fn chip_flyout(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selection: TriStateSelection,
    options: impl IntoIterator<Item = ChipOption>,
    on_change: impl Fn(TriStateSelection, &mut Window, &mut App) + 'static,
) -> ChipFlyout {
    ChipFlyout {
        id: id.into(),
        label: label.into(),
        title: None,
        selection: Rc::new(selection),
        options: options.into_iter().collect(),
        on_change: Rc::new(on_change),
        mode: ChipMode::default(),
        sort: false,
        disabled: false,
        align_end: false,
        widths: (PANEL_MIN_WIDTH, PANEL_MAX_WIDTH),
        open: None,
        on_open_change: None,
        show_active: false,
        selected_options: Vec::new(),
        search: None,
        loading: false,
        on_load_more: None,
        tabs: Vec::new(),
        active_tab: None,
        on_tab_change: None,
        top_slot: None,
    }
}

impl ChipFlyout {
    #[must_use]
    pub fn mode(mut self, mode: ChipMode) -> Self {
        self.mode = mode;
        self
    }

    /// Replaces the label in the panel.
    #[must_use]
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Orders options by label.
    #[must_use]
    pub fn sort(mut self) -> Self {
        self.sort = true;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Lines the panel up with the trailing edge of the button.
    #[must_use]
    pub fn align_end(mut self) -> Self {
        self.align_end = true;
        self
    }

    #[must_use]
    pub fn panel_width(mut self, min: f32, max: f32) -> Self {
        self.widths = (min, max);
        self
    }

    /// Lets the owner decide when the panel is open.
    #[must_use]
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    #[must_use]
    pub fn on_open_change(
        mut self,
        listener: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(listener));
        self
    }

    /// Pins a copy of every selection above the catalog. `known` names selected values that the
    /// current options leave out, such as those on another page.
    #[must_use]
    pub fn show_active(mut self, known: impl IntoIterator<Item = ChipOption>) -> Self {
        self.show_active = true;
        self.selected_options = known.into_iter().collect();
        self
    }

    /// Adds a search field. The owner filters the options.
    #[must_use]
    pub fn search(
        mut self,
        text: impl Into<String>,
        on_input: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.search = Some((text.into(), Rc::new(on_input)));
        self
    }

    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Set this while more options remain. It runs from its button and near the end of the list.
    #[must_use]
    pub fn on_load_more(mut self, load: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_load_more = Some(Rc::new(load));
        self
    }

    /// Adds tabs above the catalog. An unknown `active` tab falls back to the first.
    #[must_use]
    pub fn tabs(
        mut self,
        tabs: impl IntoIterator<Item = ChipTab>,
        active: Option<SharedString>,
        on_change: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.tabs = tabs.into_iter().collect();
        self.active_tab = active;
        self.on_tab_change = Some(Rc::new(on_change));
        self
    }

    /// Places custom content above the search field. It is built only while the panel shows.
    #[must_use]
    pub fn top_slot(
        mut self,
        build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.top_slot = Some(Rc::new(build));
        self
    }
}

/// Opens and closes the panel for the user or the owner.
#[derive(Clone)]
struct Opener {
    /// Weak, because the popover keeps a copy and the state keeps the popover.
    state: WeakEntity<ChipState>,
    controlled: bool,
    disabled: bool,
    selected: Rc<HashMap<String, TriState>>,
    on_open_change: Option<On<bool>>,
    first_focus: FirstFocus,
    active_tab: Option<usize>,
}

#[derive(Clone)]
enum FirstFocus {
    Search,
    Tab(SharedString),
    Panel,
}

impl Opener {
    fn request(&self, open: bool, window: &mut Window, cx: &mut App) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let popover = state.read(cx).popover.clone();
        if popover.read(cx).is_open() == open || (open && self.disabled) {
            return;
        }
        if !self.controlled {
            self.apply(open, true, window, cx);
        }
        if let Some(listener) = &self.on_open_change {
            listener(open, window, cx);
        }
    }

    fn apply(&self, open: bool, take_focus: bool, window: &mut Window, cx: &mut App) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let popover = state.read(cx).popover.clone();
        if !open {
            let held = state.read(cx).held.clone();
            held.close(window, cx);
            return;
        }
        popover.update(cx, |popover, cx| popover.open(window, cx));
        let target = state.update(cx, |state, cx| {
            state.leading = self.selected.keys().cloned().collect();
            state.load_armed = true;
            // The panel opens at its start, where the search field is.
            for scroll in [
                &state.body_scroll,
                &state.catalog_scroll,
                &state.active_scroll,
            ] {
                scroll.set_offset(gpui::Point::default());
            }
            state.find.update(cx, |find, cx| {
                if !find.text().is_empty() {
                    find.set_text("", window, cx);
                }
            });
            if let Some(index) = self.active_tab {
                state.tab_scroll.scroll_to_item(index);
            }
            match &self.first_focus {
                FirstFocus::Search => state.search.focus_handle(cx),
                FirstFocus::Tab(id) => tab_handle(state, id, cx),
                FirstFocus::Panel => popover.focus_handle(cx),
            }
        });
        if take_focus && state.read(cx).presence.is_shown() {
            let held = state.read(cx).held.clone();
            held.start(&target, window, cx);
        }
    }
}

fn tab_handle(state: &mut ChipState, id: &SharedString, cx: &mut App) -> FocusHandle {
    let handle = state.tab_focus.entry(id.clone());
    handle.or_insert_with(|| cx.focus_handle()).clone()
}

/// Which way an arrow key moves along a row.
fn row_move(event: &KeyDownEvent, rtl: bool) -> Option<ListMove> {
    match (event.keystroke.key.as_str(), rtl) {
        _ if event.keystroke.modifiers.modified() => None,
        ("right", false) | ("left", true) => Some(ListMove::Next),
        ("left", false) | ("right", true) => Some(ListMove::Previous),
        ("home", _) => Some(ListMove::First),
        ("end", _) => Some(ListMove::Last),
        _ => None,
    }
}

fn badge(sign: &str, count: usize, color: Rgba) -> Div {
    div()
        .px(px(TRIGGER_GAP))
        .py(px(1.))
        .rounded(px(RADIUS))
        .bg(color.opacity(BADGE_TINT))
        .text_color(color)
        .text_size(px(BADGE_FONT_SIZE))
        .font_weight(FontWeight::BOLD)
        .child(format!("{sign}{count}"))
}

/// A small text button.
fn text_button(id: &'static str, label: &'static str, window: &Window, cx: &App) -> Stateful<Div> {
    let palette = theme(window, cx);
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .flex_none()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(SMALL_RADIUS))
        .text_size(px(SMALL_FONT_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.muted)
        .cursor_pointer()
        .hover(move |style| style.bg(palette.border).text_color(palette.accent))
        .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
}

impl ChipFlyout {
    fn name(&self) -> &SharedString {
        self.title.as_ref().unwrap_or(&self.label)
    }

    fn chip(
        &self,
        id: ElementId,
        value: &str,
        label: String,
        selected: &HashMap<String, TriState>,
    ) -> TriStateChip {
        let state = selected.get(value).copied().unwrap_or_default();
        let (selection, on_change) = (self.selection.clone(), self.on_change.clone());
        let key = value.to_owned();
        tri_state_chip(id, label, state, move |next, window, cx| {
            let mut selection = (*selection).clone();
            selection.set(&key, *next);
            on_change(selection, window, cx);
        })
        .mode(self.mode)
        .indicator(match self.mode {
            ChipMode::TriState => ChipIndicator::Glyph,
            ChipMode::Multi => ChipIndicator::Tint,
        })
        .when(self.show_active, |chip| {
            chip.px(px(TIGHT_CHIP_PADDING))
                .flex_shrink_0()
                .flex_grow(1.)
                .justify_center()
        })
    }

    fn chips(&self, chips: impl IntoIterator<Item = TriStateChip>, rtl: bool) -> Div {
        row(rtl)
            .flex_wrap()
            .gap(px(GAP))
            .children(chips)
            .when(self.show_active, |chips| {
                let gap = px(-GAP);
                chips.child(
                    div()
                        .flex_grow(LAST_ROW_SPACER)
                        .map(|spacer| if rtl { spacer.mr(gap) } else { spacer.ml(gap) }),
                )
            })
    }

    fn trigger(
        &self,
        open: bool,
        opener: Opener,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let (included, excluded) = self.counts();
        let mut name = self.label.to_string();
        for (count, state) in [(included, "included"), (excluded, "excluded")] {
            if count > 0 {
                name = format!("{name}, {count} {state}");
            }
        }
        row(rtl)
            .id(self.id.clone())
            .debug_selector(|| "chip-trigger".into())
            .role(Role::Button)
            .aria_label(name)
            .aria_expanded(open)
            .report_disabled(self.disabled)
            .flex_none()
            .items_center()
            .gap(px(TRIGGER_GAP))
            .h(px(CONTROL_HEIGHT))
            .px(px(TRIGGER_PADDING))
            .rounded(px(RADIUS))
            .border_1()
            .border_color(if open { palette.accent } else { palette.border })
            .bg(if open {
                palette.surface_2.blend(palette.accent.opacity(OPEN_TINT))
            } else {
                palette.surface_2
            })
            .text_color(if open { palette.text } else { palette.muted })
            .text_size(px(FONT_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .child(self.label.clone())
            .when(included > 0, |trigger| {
                trigger.child(badge("+", included, palette.green))
            })
            .when(excluded > 0, |trigger| {
                trigger.child(badge("−", excluded, palette.red))
            })
            .map(|trigger| {
                if self.disabled {
                    return trigger.opacity(DISABLED_OPACITY).cursor_not_allowed();
                }
                trigger
                    .focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .hover(move |style| {
                        let style = style.border_color(palette.accent).text_color(palette.text);
                        if open {
                            style
                        } else {
                            style.bg(palette.surface_2.blend(palette.text.opacity(HOVER_LIFT)))
                        }
                    })
                    .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
                    .on_click(move |_, window, cx| opener.request(!open, window, cx))
            })
            .reveal_on_focus()
    }

    fn counts(&self) -> (usize, usize) {
        (
            self.selection.included().len(),
            self.selection.excluded().len(),
        )
    }

    fn header(&self, state: &Entity<ChipState>, opener: &Opener, window: &Window, cx: &App) -> Div {
        let palette = theme(window, cx);
        let has_selection = self.counts() != (0, 0);
        let clear = {
            let (popover, on_change) = (state.read(cx).popover.clone(), self.on_change.clone());
            move |window: &mut Window, cx: &mut App| {
                // The button goes away with the last selection, so focus moves off it first.
                window.focus(&popover.focus_handle(cx), cx);
                on_change(TriStateSelection::default(), window, cx);
            }
        };
        let close = opener.clone();
        row(TextDirection::is_rtl(cx))
            .flex_none()
            .items_center()
            .gap(px(GAP))
            .px(px(HEADER_PADDING_X))
            .py(px(HEADER_PADDING_Y))
            .border_b_1()
            .border_color(palette.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(TITLE_FONT_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.name().clone()),
            )
            .map(|header| {
                if has_selection {
                    header.child(
                        text_button("chip-clear", "Clear", window, cx)
                            .on_click(move |_, window, cx| clear(window, cx))
                            .child("Clear"),
                    )
                } else if self.show_active {
                    // Keeps the room, so the first selection does not resize the panel.
                    header.child(
                        div()
                            .px(px(6.))
                            .text_size(px(SMALL_FONT_SIZE))
                            .invisible()
                            .child("Clear"),
                    )
                } else {
                    header
                }
            })
            .child(
                text_button("chip-close", "Close", window, cx)
                    .on_click(move |_, window, cx| close.request(false, window, cx))
                    .text_size(px(TITLE_FONT_SIZE))
                    .child("×"),
            )
    }

    /// A framed field around a plain input.
    fn field(input: &Entity<TextInput>, font_size: f32, window: &Window, cx: &App) -> Div {
        let palette = theme(window, cx);
        let focused = input.focus_handle(cx).is_focused(window);
        div()
            .h(px(CONTROL_HEIGHT))
            .px(px(FIELD_PADDING))
            .rounded(px(SMALL_RADIUS))
            .border_1()
            .border_color(if focused {
                palette.accent
            } else {
                palette.border
            })
            .bg(palette.bg)
            .text_size(px(font_size))
            .child(input.clone())
    }

    fn active_section(
        &self,
        state: &Entity<ChipState>,
        selected: &HashMap<String, TriState>,
        moved: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let known: HashMap<&str, &ChipOption> = self
            .selected_options
            .iter()
            .chain(&self.options)
            .map(|option| (option.value.as_str(), option))
            .collect();
        let (find, scroll, list_focus, body) = {
            let state = state.read(cx);
            (
                state.find.clone(),
                state.active_scroll.clone(),
                state.active_list_focus.clone(),
                state.body_scroll.clone(),
            )
        };
        let query = find.read(cx).text().to_owned();
        let none = state.read(cx).order.values().is_empty();
        let visible: Vec<String> = state
            .read(cx)
            .order
            .matching(&query, |value| known.get(value).copied())
            .into_iter()
            .map(str::to_owned)
            .collect();

        // When the focused chip leaves, focus moves to its neighbor.
        let handles: Rc<[FocusHandle]> = state.update(cx, |state, cx| {
            let gone = state.visible.iter().position(|value| {
                let focus = state.active_focus.get(value);
                focus.is_some_and(|focus| focus.is_focused(window)) && !visible.contains(value)
            });
            let places: HashMap<&String, usize> = visible.iter().zip(0..).collect();
            let next = gone.map(|index| {
                let (before, after) = state.visible.split_at(index);
                let mut neighbors = after.iter().chain(before.iter().rev());
                neighbors.find_map(|value| places.get(value).copied())
            });
            state
                .active_focus
                .retain(|value, _| places.contains_key(value));
            for value in &visible {
                state
                    .active_focus
                    .entry(value.clone())
                    .or_insert_with(|| cx.focus_handle());
            }
            state.visible.clone_from(&visible);
            if let Some(next) = next {
                let target = match next {
                    Some(index) => {
                        state.active_scroll.scroll_to_item(index);
                        state.active_focus[&visible[index]].clone()
                    }
                    None => state.active_list_focus.clone(),
                };
                let popover = state.popover.clone();
                window.defer(cx, move |window, cx| {
                    // The change may have closed the panel, which already moved the focus.
                    if popover.read(cx).is_shown() {
                        window.focus(&target, cx);
                    }
                });
            }
            let handles = visible
                .iter()
                .map(|value| state.active_focus[value].clone());
            handles.collect()
        });
        let focused = handles.iter().position(|focus| focus.is_focused(window));
        let stop = state.update(cx, |state, _| {
            if let Some(index) = focused {
                state.active_stop = Some(visible[index].clone());
            }
            let kept = state.active_stop.as_ref();
            kept.and_then(|stop| visible.iter().position(|value| value == stop))
        });
        let chips =
            visible
                .iter()
                .zip(handles.iter())
                .enumerate()
                .map(|(index, (value, focus))| {
                    let option = known.get(value.as_str());
                    let label =
                        option.map_or_else(|| value.clone(), |option| option.qualified_label());
                    let revealed = moved && focused == Some(index);
                    let stop = index == stop.unwrap_or(0);
                    let selector = format!("active-{value}");
                    self.chip(
                        ElementId::from(SharedString::from(selector.clone())),
                        value,
                        label,
                        selected,
                    )
                    .tab_stop(stop)
                    .track_focus(&focus.clone().tab_stop(stop))
                    .debug_selector(move || selector)
                    .max_w_full()
                    .when(revealed, |chip| {
                        chip.overlay(reveal(vec![scroll.clone(), body.clone()]))
                    })
                });
        let height = (f32::from(window.viewport_size().height) * ACTIVE_MAX_SHARE)
            .clamp(ACTIVE_MIN_HEIGHT, ACTIVE_HEIGHT);
        let (included, excluded) = self.counts();
        let empty = visible.is_empty();
        let find_revealed = moved && find.focus_handle(cx).is_focused(window);
        div()
            .id("active")
            .role(Role::Group)
            .aria_label("Active")
            // A long selection wraps inside the panel instead of widening it.
            .w_0()
            .min_w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(GROUP_GAP))
            .text_size(px(FONT_SIZE))
            .child(
                row(rtl)
                    .items_center()
                    .gap(px(GAP))
                    .child(div().font_weight(FontWeight::BOLD).child("ACTIVE"))
                    .child(badge("+", included, palette.green))
                    .when(self.mode == ChipMode::TriState, |heading| {
                        heading.child(badge("−", excluded, palette.red))
                    })
                    .child(div().flex_1())
                    .child(
                        Self::field(&find, SMALL_FONT_SIZE, window, cx)
                            .debug_selector(|| "chip-find".into())
                            .relative()
                            .children(find_revealed.then(|| reveal(vec![body.clone()])))
                            .w(gpui::relative(FIND_WIDTH)),
                    ),
            )
            .child(
                if empty {
                    div().child(status(
                        if none {
                            "Selected options appear here."
                        } else {
                            "No matching active options."
                        },
                        window,
                        cx,
                    ))
                } else {
                    // The chips are its own children, so it can scroll to each of them.
                    self.chips(chips, rtl).content_start()
                }
                .id("active-list")
                .debug_selector(|| "active-list".into())
                .role(Role::Toolbar)
                .aria_label("Active options")
                .track_focus(&list_focus)
                .h(px(height))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .on_key_down({
                    let (handles, scroll) = (handles.clone(), scroll.clone());
                    move |event, window, cx| {
                        let from = handles.iter().position(|focus| focus.is_focused(window));
                        let (Some(from), Some(movement)) = (from, row_move(event, rtl)) else {
                            return;
                        };
                        // This row stops at its ends.
                        let at_end = match movement {
                            ListMove::Next => from + 1 == handles.len(),
                            ListMove::Previous => from == 0,
                            ListMove::First | ListMove::Last => false,
                        };
                        let next = move_in_list(handles.len(), Some(from), movement, |_| true);
                        if let Some(next) = next.filter(|_| !at_end) {
                            window.focus(&handles[next], cx);
                            scroll.scroll_to_item(next);
                        }
                        cx.stop_propagation();
                    }
                }),
            )
    }

    fn tab_strip(
        &self,
        state: &Entity<ChipState>,
        active: &SharedString,
        moved: bool,
        window: &Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let handles: Rc<[FocusHandle]> = state.update(cx, |state, cx| {
            let held = state.held.clone();
            state
                .tab_focus
                .retain(|id, focus| self.tabs.iter().any(|tab| tab.id == *id) || held.had(focus));
            self.tabs
                .iter()
                .map(|tab| tab_handle(state, &tab.id, cx))
                .collect()
        });
        let scroll = state.read(cx).tab_scroll.clone();
        let body = state.read(cx).body_scroll.clone();
        let tabs = self
            .tabs
            .iter()
            .zip(handles.iter())
            .enumerate()
            .map(|(index, (tab, focus))| {
                let selected = tab.id == *active;
                let revealed = moved && focus.is_focused(window);
                let (id, on_change) = (tab.id.clone(), self.on_tab_change.clone());
                div()
                    .id(tab.id.clone())
                    .debug_selector(|| format!("tab-{}", tab.id))
                    .role(Role::Tab)
                    .aria_label(tab.label.clone())
                    .aria_selected(selected)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(self.tabs.len())
                    .track_focus(&focus.clone().tab_stop(selected))
                    .flex_none()
                    .px(px(TAB_PADDING_X))
                    .py(px(TAB_PADDING_Y))
                    .border_b(px(TAB_RULE))
                    .border_color(if selected {
                        palette.accent
                    } else {
                        palette.accent.opacity(0.)
                    })
                    .text_color(if selected {
                        palette.accent
                    } else {
                        palette.muted
                    })
                    .text_size(px(FONT_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .when(!selected, |tab| {
                        tab.hover(move |style| style.text_color(palette.text))
                    })
                    .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
                    .on_click(move |_, window, cx| {
                        if let Some(on_change) = &on_change {
                            on_change(&id, window, cx);
                        }
                    })
                    .child(tab.label.clone())
                    .relative()
                    .children(revealed.then(|| reveal(vec![scroll.clone(), body.clone()])))
            });
        row(rtl)
            .id("tabs")
            .role(Role::TabList)
            .aria_label(format!("{} tabs", self.name()))
            .flex_none()
            .gap(px(GAP))
            .border_b_1()
            .border_color(palette.border)
            .overflow_x_scroll()
            .track_scroll(&scroll)
            .children(tabs)
            // Arrows only move focus. Changing tabs may start a request, so it takes Enter or Space.
            .on_key_down(move |event, window, cx| {
                let from = handles.iter().position(|focus| focus.is_focused(window));
                let next = row_move(event, rtl)
                    .and_then(|movement| move_in_list(handles.len(), from, movement, |_| true));
                if let Some(next) = next {
                    window.focus(&handles[next], cx);
                    scroll.scroll_to_item(next);
                    cx.stop_propagation();
                }
            })
    }

    fn catalog(
        &self,
        state: &Entity<ChipState>,
        selected: &HashMap<String, TriState>,
        moved: bool,
        window: &Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let (focus, more, areas, leading) = state.update(cx, |state, cx| {
            let values: HashSet<&String> =
                self.options.iter().map(|option| &option.value).collect();
            let held = state.held.clone();
            (state.catalog_focus).retain(|value, focus| values.contains(value) || held.had(focus));
            for value in values {
                if !state.catalog_focus.contains_key(value) {
                    let focus = cx.focus_handle().tab_stop(true);
                    state.catalog_focus.insert(value.clone(), focus);
                }
            }
            let mut areas = vec![state.body_scroll.clone()];
            if self.show_active {
                areas.insert(0, state.catalog_scroll.clone());
            }
            let leading = if self.show_active {
                HashSet::new()
            } else {
                state.leading.clone()
            };
            let more = state.more_focus.clone().tab_stop(true);
            (state.catalog_focus.clone(), more, areas, leading)
        });
        let cx = &*cx;
        let mut parts = Vec::new();
        for (index, group) in
            group_chips_for_language(&self.options, self.sort, &leading, Language::current(cx))
                .iter()
                .enumerate()
        {
            if !group.name.is_empty() {
                parts.push(
                    div()
                        .when(index > 0, |header| header.mt(px(GROUP_GAP)))
                        .mb(px(GAP))
                        .pb(px(GAP))
                        .border_b_1()
                        .border_color(palette.border)
                        .text_size(px(FONT_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .child(group.name.to_uppercase())
                        .into_any_element(),
                );
            }
            let chips = group.options.iter().map(|option| {
                let selector = format!("chip-{}", option.value);
                let id = ElementId::from(SharedString::from(selector.clone()));
                self.chip(id, &option.value, option.label.clone(), selected)
                    .when(self.show_active, |chip| {
                        chip.aria_label(option.qualified_label())
                    })
                    .debug_selector(move || selector)
                    .track_focus(&focus[&option.value])
                    .when(moved && focus[&option.value].is_focused(window), |chip| {
                        chip.overlay(reveal(areas.clone()))
                    })
            });
            parts.push(self.chips(chips, rtl).into_any_element());
        }
        if self.loading {
            parts.push(status("Loading…", window, cx).into_any_element());
        } else if self.search.is_some() && self.options.is_empty() {
            parts.push(status("No matches.", window, cx).into_any_element());
        }
        if let Some(load) = self.on_load_more.clone().filter(|_| !self.loading) {
            let (click, state) = (load.clone(), state.clone());
            parts.push(
                row(rtl)
                    .relative()
                    .justify_center()
                    .mt(px(GAP))
                    .child(
                        text_button("chip-load-more", "Load more", window, cx)
                            .border_1()
                            .border_color(palette.border)
                            .on_click(move |_, window, cx| click(window, cx))
                            .track_focus(&more)
                            .child("Load more"),
                    )
                    .child(
                        canvas(
                            move |bounds, window, cx| load_ahead(&state, load, bounds, window, cx),
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .children((moved && more.is_focused(window)).then(|| reveal(areas)))
                    .into_any_element(),
            );
        }
        parts
    }
}

/// Asks for the next page once when the end of the list comes near.
fn load_ahead(
    state: &Entity<ChipState>,
    load: Action,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let near = bounds.top() < window.content_mask().bounds.bottom() + px(LOAD_AHEAD);
    let armed = state.update(cx, |state, _| {
        std::mem::replace(&mut state.load_armed, !near)
    });
    if near && armed {
        window.defer(cx, move |window, cx| load(window, cx));
    }
}

fn status(text: &'static str, window: &Window, cx: &App) -> impl IntoElement + use<> {
    div()
        .id(text)
        .debug_selector(move || text.into())
        .role(Role::Status)
        .aria_label(text)
        .px(px(2.))
        .py(px(GAP))
        .text_center()
        .text_size(px(SMALL_FONT_SIZE))
        .text_color(theme(window, cx).muted)
        .child(text)
}

impl RenderOnce for ChipFlyout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::from((self.id.clone(), "chips"));
        let state = window.use_keyed_state(key, cx, ChipState::new);
        let search_label = format!("Search {}", self.name());
        let placeholder = if self.show_active {
            "Search catalog…"
        } else {
            "Search…"
        };
        state.read(cx).search.clone().update(cx, |search, cx| {
            search.set_aria_label(search_label.into(), cx);
            search.set_placeholder(placeholder.into(), cx);
        });
        let mut selected = HashMap::new();
        for (values, value) in [
            (self.selection.included(), TriState::Included),
            (self.selection.excluded(), TriState::Excluded),
        ] {
            selected.extend(values.iter().map(|key| (key.clone(), value)));
        }
        let selected = Rc::new(selected);
        let active_tab = self
            .active_tab
            .clone()
            .filter(|active| self.tabs.iter().any(|tab| tab.id == *active))
            .or_else(|| self.tabs.first().map(|tab| tab.id.clone()));
        let opener = Opener {
            state: state.downgrade(),
            controlled: self.open.is_some(),
            disabled: self.disabled,
            selected: selected.clone(),
            on_open_change: self.on_open_change.clone(),
            first_focus: match &active_tab {
                _ if self.search.is_some() => FirstFocus::Search,
                Some(tab) => FirstFocus::Tab(tab.clone()),
                None => FirstFocus::Panel,
            },
            active_tab: (active_tab.as_ref())
                .and_then(|active| self.tabs.iter().position(|tab| tab.id == *active)),
        };

        let popover = state.read(cx).popover.clone();
        let open = popover.read(cx).is_open();
        let held = state.read(cx).held.clone();
        held.follow(window, cx);
        let mounted = state.update(cx, |state, _| {
            if self.loading || state.loaded != self.options.len() {
                state.load_armed = true;
                state.loaded = self.options.len();
            }
            state.on_search = self.search.as_ref().map(|(_, on_input)| on_input.clone());
            std::mem::replace(&mut state.mounted, true)
        });
        if let Some(wanted) = self.open.filter(|wanted| *wanted != open) {
            let opener = opener.clone();
            // A panel that starts open leaves focus where it is.
            window.defer(cx, move |window, cx| {
                opener.apply(wanted, mounted, window, cx)
            });
        }
        // After the owner's own change, which may have closed the panel.
        let hidden = opener.clone();
        let place = state.read(cx).presence.clone();
        let presence = place.track(window, cx, move |window, cx| {
            hidden.request(false, window, cx);
        });
        if let Some((text, _)) = &self.search
            && *text != state.read(cx).owner_text
        {
            state.update(cx, |state, cx| {
                state.owner_text.clone_from(text);
                let text = text.clone();
                cx.defer_in(window, move |state, window, cx| {
                    if state.search_text != text {
                        // Recorded as the field holds it, so the owner does not hear the change.
                        state.search_text = state.search.update(cx, |search, cx| {
                            search.set_text(text, window, cx);
                            search.text().to_owned()
                        });
                    }
                });
            });
        }
        if self.show_active {
            let (gained, empty) = state.update(cx, |state, _| {
                let gained = state.order.update(&self.selection);
                (gained, state.order.values().is_empty())
            });
            let find = state.read(cx).find.clone();
            if gained {
                state
                    .read(cx)
                    .active_scroll
                    .set_offset(gpui::Point::default());
            }
            if (gained || empty) && !find.read(cx).text().is_empty() {
                window.defer(cx, move |window, cx| {
                    find.update(cx, |find, cx| find.set_text("", window, cx));
                });
            }
        }

        let trigger = self.trigger(open, opener.clone(), window, cx);
        let panel = open.then(|| {
            let moved = state.update(cx, |state, cx| state.watch.moved(window, cx));
            let (body_scroll, catalog_scroll, slot_focus) = {
                let state = state.read(cx);
                let (body, catalog) = (&state.body_scroll, &state.catalog_scroll);
                (body.clone(), catalog.clone(), state.slot_focus.clone())
            };
            let header = self.header(&state, &opener, window, cx);
            let active = self
                .show_active
                .then(|| self.active_section(&state, &selected, moved, window, cx));
            let tabs = active_tab
                .as_ref()
                .map(|active| self.tab_strip(&state, active, moved, window, cx));
            let slot = self.top_slot.as_ref().map(|build| {
                let revealed = moved && slot_focus.contains_focused(window, cx);
                focus_group(&slot_focus, &popover.focus_handle(cx))
                    .relative()
                    .flex_none()
                    .child(build(window, cx))
                    .children(revealed.then(|| reveal(vec![body_scroll.clone()])))
            });
            let search = self.search.as_ref().map(|_| {
                let search = &state.read(cx).search;
                let revealed = moved && search.focus_handle(cx).is_focused(window);
                Self::field(search, FONT_SIZE, window, cx)
                    .relative()
                    .children(revealed.then(|| reveal(vec![body_scroll.clone()])))
                    .flex_none()
                    .debug_selector(|| "chip-search".into())
            });
            let catalog = div()
                .id("catalog")
                .debug_selector(|| "chip-catalog".into())
                .flex()
                .flex_col()
                .gap(px(GAP))
                .when_some(active_tab.as_ref(), |catalog, active| {
                    let label = self.tabs.iter().find(|tab| tab.id == *active);
                    catalog
                        .role(Role::TabPanel)
                        .when_some(label, |catalog, tab| catalog.aria_label(tab.label.clone()))
                })
                // With pinned chips the catalog scrolls by itself. Otherwise the whole body does.
                .map(|catalog| {
                    if self.show_active {
                        (catalog.min_h(px(CATALOG_MIN_HEIGHT)).overflow_y_scroll())
                            .track_scroll(&catalog_scroll)
                    } else {
                        catalog.flex_none()
                    }
                })
                .children(self.catalog(&state, &selected, moved, window, cx));
            let body = div()
                .id("body")
                .flex()
                .flex_col()
                .min_h_0()
                .gap(px(GAP))
                .px(px(BODY_PADDING_X))
                .py(px(BODY_PADDING_Y))
                .overflow_y_scroll()
                .track_scroll(&body_scroll)
                .children(active)
                .children(tabs)
                .children(slot)
                .children(search)
                .child(catalog);
            let (min, max) = self.widths;
            let height = window.viewport_size().height * PANEL_MAX_HEIGHT;
            let content = div()
                .flex()
                .flex_col()
                .min_h_0()
                .debug_selector(|| "chip-panel".into())
                .min_w(px(min))
                .max_w(px(max))
                .max_h(height)
                .overflow_hidden()
                .child(header)
                .child(body);
            let surface = glass_menu("surface")
                .plain()
                .overflow_visible()
                .child(content);
            let dismiss = opener.clone();
            anchored_popover(&popover, place.around(surface))
                .placement(if self.align_end != TextDirection::is_rtl(cx) {
                    Placement::BelowEnd
                } else {
                    Placement::BelowStart
                })
                .role(Role::Dialog)
                .aria_label(format!("{} filter", self.name()))
                .veto_dismiss(move |_, window, cx| {
                    dismiss.request(false, window, cx);
                    true
                })
        });
        let panel = panel.unwrap_or_else(|| anchored_popover(&popover, gpui::Empty));
        div()
            .flex_none()
            .child(popover_anchor(&popover, trigger))
            .child(panel)
            .child(presence)
    }
}
