//! A single choice from a list that opens on demand.

use super::{
    combobox::{ComboList, ComboRow, ComboSpec, combobox},
    seg_buttons::hint,
    support::{
        CHEVRON_DOWN, DISABLED_OPACITY, HOVER_OPACITY, On, OnRef, TextDirection, focus_ring, icon,
        row,
    },
};
use crate::HostStyle;
use crate::{popover::Placement, theme::theme};
use gpui::{AnyElement, App, ElementId, SharedString, Window, div, prelude::*, px};
use std::rc::Rc;

const HEIGHT: f32 = 28.;
const FONT_SIZE: f32 = 13.;
const RADIUS: f32 = 6.;
const PADDING_START: f32 = 10.;
const PADDING_END: f32 = 8.;
const CHEVRON_SIZE: f32 = 14.;
const LIST_MIN_WIDTH: f32 = 160.;
const LIST_MAX_HEIGHT: f32 = 320.;
const LIST_PADDING: f32 = 4.;
const ROW_PADDING_X: f32 = 12.;
const ROW_PADDING_Y: f32 = 8.;
const ROW_GAP: f32 = 8.;
const SELECTED_TINT: f32 = 0.14;
const SELECTED_ACTIVE_TINT: f32 = 0.2;

/// Draws an icon. The chosen option shows it in the list and on the trigger.
type Icon = Rc<dyn Fn() -> AnyElement>;

pub struct SelectOption {
    value: SharedString,
    label: SharedString,
    disabled: bool,
    title: Option<SharedString>,
    icon: Option<Icon>,
}

impl SelectOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
            title: None,
            icon: None,
        }
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A hint, such as why the option is disabled.
    #[must_use]
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Shown before the label, in the list and on the trigger.
    #[must_use]
    pub fn icon<E: IntoElement>(mut self, icon: impl Fn() -> E + 'static) -> Self {
        self.icon = Some(Rc::new(move || icon().into_any_element()));
        self
    }
}

#[derive(Clone, Default)]
pub struct SelectStyle {
    /// Applies to both disabled triggers and disabled rows.
    pub disabled_opacity: Option<f32>,
    /// Highlight only the active row. Selection remains exposed to accessibility.
    pub active_only: bool,
    pub hide_focus_when_open: bool,
    /// The focusable wrapper controls how much room the select takes in a flex layout.
    pub root: gpui::StyleRefinement,
    pub trigger: gpui::StyleRefinement,
    pub hover: gpui::StyleRefinement,
    pub focus_visible: gpui::StyleRefinement,
    pub chevron: gpui::StyleRefinement,
    pub panel: gpui::StyleRefinement,
    pub list: gpui::StyleRefinement,
    pub row: gpui::StyleRefinement,
    /// When set, pointer hover leaves the keyboard-active row unchanged.
    pub row_hover: Option<gpui::StyleRefinement>,
    pub active: gpui::StyleRefinement,
    pub selected: gpui::StyleRefinement,
}

type TriggerBuilder = Box<dyn FnOnce(SharedString, bool, bool) -> AnyElement>;

#[derive(IntoElement)]
pub struct SelectFlyout {
    keys: super::combobox::ListKeys,
    open: Option<bool>,
    on_open_change: Option<On<bool>>,
    match_trigger_width: bool,
    anchor_insets: gpui::Edges<gpui::Pixels>,
    consume_outside_press: bool,
    occlude_backdrop: bool,
    round_offset: bool,
    scroll_panel: bool,
    scrollbar: Option<gpui::Hsla>,
    selected_highlight: Option<gpui::StyleRefinement>,
    truncate_labels: bool,
    trigger: Option<TriggerBuilder>,
    placement: Placement,
    style: Option<Rc<SelectStyle>>,
    id: ElementId,
    label: SharedString,
    value: Option<SharedString>,
    options: Vec<SelectOption>,
    placeholder: SharedString,
    title: Option<SharedString>,
    disabled: bool,
    on_change: OnRef<SharedString>,
}

pub fn select_flyout(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: Option<SharedString>,
    options: impl IntoIterator<Item = SelectOption>,
    on_change: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
) -> SelectFlyout {
    SelectFlyout {
        keys: Default::default(),
        open: None,
        id: id.into(),
        label: label.into(),
        value,
        options: options.into_iter().collect(),
        placeholder: "Select…".into(),
        trigger: None,
        on_open_change: None,
        match_trigger_width: false,
        anchor_insets: Default::default(),
        consume_outside_press: false,
        occlude_backdrop: false,
        round_offset: false,
        scroll_panel: false,
        scrollbar: None,
        selected_highlight: None,
        truncate_labels: false,
        placement: Placement::BelowStart,
        style: None,
        title: None,
        disabled: false,
        on_change: Rc::new(on_change),
    }
}

impl SelectFlyout {
    /// Let the owner decide whether to open. The next render supplies the initial selection.
    #[must_use]
    pub fn controlled_open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// Cycle through enabled rows with Tab and Shift-Tab.
    #[must_use]
    pub fn cycle_tab(mut self) -> Self {
        self.keys.cycle_tab = true;
        self
    }

    /// Keep the active row when moving past either end.
    #[must_use]
    pub fn stop_at_ends(mut self) -> Self {
        self.keys.stop_at_ends = true;
        self
    }

    #[must_use]
    pub fn without_typeahead(mut self) -> Self {
        self.keys.without_typeahead = true;
        self
    }

    /// Keep shortcuts and unhandled keys off the page while open. Escape still dismisses.
    #[must_use]
    pub fn consume_unhandled_keys(mut self) -> Self {
        self.keys.consume_unhandled = true;
        self
    }

    /// Scroll the panel and its padding together. List styles refine the same element after panel styles.
    #[must_use]
    pub fn scroll_panel(mut self) -> Self {
        self.scroll_panel = true;
        self
    }

    /// Scroll the whole panel with a draggable scrollbar when it overflows.
    #[must_use]
    pub fn panel_scrollbar(mut self, color: gpui::Hsla) -> Self {
        self.scroll_panel = true;
        self.scrollbar = Some(color);
        self
    }

    /// Refine a selected row when active or independently hovered.
    #[must_use]
    pub fn selected_highlight(mut self, style: gpui::StyleRefinement) -> Self {
        self.selected_highlight = Some(style);
        self
    }

    /// Measure placement and minimum width inside the trigger's border.
    #[must_use]
    pub fn anchor_insets(mut self, insets: gpui::Edges<gpui::Pixels>) -> Self {
        self.anchor_insets = insets;
        self
    }

    /// Keep the list at least as wide as the trigger, within the window.
    pub fn match_trigger_width(mut self) -> Self {
        self.match_trigger_width = true;
        self
    }

    /// Prevent a dismissing press from starting an action beneath the list.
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

    /// Ellipsize labels inside constrained rows. Accessibility and search keep the full label.
    pub fn truncate_labels(mut self) -> Self {
        self.truncate_labels = true;
        self
    }

    pub fn on_open_change(
        mut self,
        listener: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(listener));
        self
    }

    /// Replace the face with non-interactive host content. Receives the shown label and open state.
    #[must_use]
    pub fn trigger<E: IntoElement>(
        self,
        build: impl FnOnce(SharedString, bool) -> E + 'static,
    ) -> Self {
        self.trigger_with_focus(move |text, open, _| build(text, open))
    }

    /// Build the face with the label, open state and keyboard focus visibility.
    #[must_use]
    pub fn trigger_with_focus<E: IntoElement>(
        mut self,
        build: impl FnOnce(SharedString, bool, bool) -> E + 'static,
    ) -> Self {
        self.trigger = Some(Box::new(move |text, open, focus_visible| {
            build(text, open, focus_visible).into_any_element()
        }));
        self
    }

    #[must_use]
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    #[must_use]
    pub fn with_style(mut self, style: SelectStyle) -> Self {
        self.style = Some(Rc::new(style));
        self
    }

    /// Shown when the value matches no option, or one without a label.
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// A hint for the control as a whole.
    #[must_use]
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for SelectFlyout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let is_selected = |option: &SelectOption| self.value.as_ref() == Some(&option.value);
        let rows: Rc<[ComboRow]> = self
            .options
            .iter()
            .map(|option| ComboRow {
                key: option.value.clone(),
                label: option.label.clone(),
                title: option.title.clone(),
                enabled: !option.disabled,
                selected: is_selected(option),
            })
            .collect();
        let selected = self.options.iter().find(|option| is_selected(option));
        // An option without a label looks like no selection.
        let shown = selected.filter(|option| !option.label.is_empty());
        let known = shown.is_some();
        let selected_icon = shown.and_then(|option| option.icon.clone());
        let text = shown.map_or(self.placeholder, |option| option.label.clone());
        let values: Rc<[SharedString]> = rows.iter().map(|row| row.key.clone()).collect();
        let on_change = self.on_change;
        let spec = ComboSpec {
            popout_gap: None,
            id: self.id,
            label: self.label,
            value: text.clone(),
            selected: self.value.clone(),
            rows: rows.clone(),
            disabled: self.disabled,
            is_menu: true,
            placement: self.placement,
            keys: self.keys,
            controlled_open: self.open,
            on_open_change: self.on_open_change,
            match_trigger_width: self.match_trigger_width,
            consume_outside_press: self.consume_outside_press,
            occlude_backdrop: self.occlude_backdrop,
            round_offset: self.round_offset,
            scroll_panel: self.scroll_panel,
            scrollbar: self.scrollbar,
            anchor_insets: self.anchor_insets,
            independent_hover: self.style.as_ref().is_some_and(|s| s.row_hover.is_some()),
            on_commit: Rc::new(move |index, window, cx| on_change(&values[index], window, cx)),
        };
        let options = self.options;
        let style = self.style.as_ref();
        let disabled_opacity = style
            .and_then(|s| s.disabled_opacity)
            .unwrap_or(DISABLED_OPACITY);
        let active_only = style.is_some_and(|s| s.active_only);
        let mut hide_focus = false;
        let root = combobox(
            spec,
            window,
            cx,
            |view, _, _| {
                hide_focus = view.open && style.is_some_and(|s| s.hide_focus_when_open);
                let face = if let Some(trigger) = self.trigger {
                    div().child(trigger(text, view.open, view.focus_visible && !hide_focus))
                } else {
                    row(rtl)
                        .items_center()
                        .gap(px(ROW_GAP))
                        .h(px(HEIGHT))
                        .map(|face| {
                            let (start, end) = (px(PADDING_START), px(PADDING_END));
                            if rtl {
                                face.pr(start).pl(end)
                            } else {
                                face.pl(start).pr(end)
                            }
                        })
                        .rounded(px(RADIUS))
                        .border_1()
                        .border_color(if view.open {
                            palette.accent
                        } else {
                            palette.border
                        })
                        .bg(palette.surface_2)
                        .text_size(px(FONT_SIZE))
                        .text_color(if known { palette.text } else { palette.muted })
                        .children(selected_icon.map(|icon| icon()))
                        .child(div().flex_1().min_w_0().truncate().child(text))
                        .child(
                            icon(CHEVRON_DOWN, CHEVRON_SIZE)
                                .text_color(palette.muted)
                                .host_style(self.style.as_ref().map(|s| &s.chevron)),
                        )
                };
                face.host_style(self.style.as_ref().map(|s| &s.trigger))
                    .when_some(
                        self.style.clone().filter(|_| !self.disabled),
                        |face, style| face.hover(move |hover| hover.host_style(Some(&style.hover))),
                    )
                    .into_any_element()
            },
            |view, window, cx| ComboList {
                panel_style: self.style.as_ref().map(|s| Box::new(s.panel.clone())),
                surface: if self.scroll_panel {
                    crate::glass::plain_menu_surface(window, cx).text_sm()
                } else {
                    div()
                }
                .min_w(px(LIST_MIN_WIDTH))
                .max_h(px(LIST_MAX_HEIGHT))
                .py(px(LIST_PADDING))
                .when(self.scroll_panel, |panel| {
                    panel.host_style(self.style.as_ref().map(|s| &s.panel))
                })
                .host_style(self.style.as_ref().map(|s| &s.list)),
                notice: None,
                rows: options
                    .into_iter()
                    .zip(rows.iter())
                    .enumerate()
                    .map(|(index, (option, state))| {
                        let active = view.active == Some(index);
                        let highlight = self
                            .selected_highlight
                            .as_ref()
                            .filter(|_| state.selected && !active_only);
                        row(rtl)
                            .items_center()
                            .gap(px(ROW_GAP))
                            .px(px(ROW_PADDING_X))
                            .py(px(ROW_PADDING_Y))
                            .text_size(px(FONT_SIZE))
                            .whitespace_nowrap()
                            .host_style(self.style.as_ref().map(|s| &s.row))
                            .when(active, |row| {
                                row.bg(palette.text.opacity(HOVER_OPACITY))
                                    .host_style(self.style.as_ref().map(|s| &s.active))
                            })
                            .when(state.selected && !active_only, |row| {
                                let tint = if active {
                                    SELECTED_ACTIVE_TINT
                                } else {
                                    SELECTED_TINT
                                };
                                row.bg(palette.accent.opacity(tint))
                                    .text_color(palette.accent)
                                    .host_style(self.style.as_ref().map(|s| &s.selected))
                                    .when(active, |row| row.host_style(highlight))
                            })
                            .when_some(
                                self.style
                                    .as_ref()
                                    .and_then(|s| s.row_hover.as_ref())
                                    .filter(|_| state.enabled),
                                |row, hover| {
                                    let hover = highlight.unwrap_or(hover).clone();
                                    row.hover(move |s| s.host_style(Some(&hover)))
                                },
                            )
                            .when(!state.enabled, |row| {
                                row.opacity(disabled_opacity).cursor_not_allowed()
                            })
                            .children(option.icon.map(|icon| icon()))
                            .map(|row| {
                                if self.truncate_labels {
                                    row.child(div().min_w_0().truncate().child(option.label))
                                } else {
                                    row.child(option.label)
                                }
                            })
                    })
                    .collect(),
            },
        )
        .host_style(self.style.as_ref().map(|s| &s.root))
        .when_some(self.title, |root, title| {
            root.aria_description(title.clone()).tooltip(hint(title))
        });
        root.when(!hide_focus, |root| {
            root.focus_visible(move |style| {
                style
                    .shadow(focus_ring(palette.border))
                    .host_style(self.style.as_ref().map(|s| &s.focus_visible))
            })
        })
        .when(self.disabled, |root| {
            root.opacity(disabled_opacity).cursor_not_allowed()
        })
    }
}
