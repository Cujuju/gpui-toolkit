//! Chooses an expiration from a ladder the owner supplies, in the owner's order.

use super::{
    combobox::{ComboList, ComboRow, ComboSpec, combobox},
    support::{On, OnRef, POPOUT_GAP, PRESSED_OPACITY, TextDirection, focus_ring, row},
};
use crate::{
    glass::readable,
    popover::Placement,
    theme::theme,
    tooltip::{describe_entries, kv_tooltip},
};
use cujuju_core::date::{
    CalendarDate, DteStop, dte_color, format_dte, format_long_date, format_month_day,
};
use gpui::{
    AnyElement, App, ElementId, FontWeight, Pixels, Rgba, SharedString, Window, div, prelude::*,
    px, rgb, rgba,
};
use std::rc::Rc;

const RADIUS: f32 = 6.;
const LIST_MIN_WIDTH: f32 = 132.;
const LIST_MAX_HEIGHT: f32 = 260.;
const LIST_PADDING: f32 = 3.;
const ROW_PADDING_X: f32 = 7.;
const ROW_PADDING_Y: f32 = 4.;
const ROW_GAP: f32 = 12.;
const ROW_HOVER: f32 = 0.07;
const NOTE_MAX_WIDTH: f32 = 160.;
const SELECTED_TINT: f32 = 0.18;
const SELECTED_RAIL: f32 = 3.;
const DISABLED_OPACITY: f32 = 0.3;
const ADJUSTED_NOTE: u32 = 0xfb923c;
const ADJUSTED_ROW: u32 = 0xfb923c1a;
const EXPIRED: u32 = 0xf87171;
const THIS_WEEK: u32 = 0xfb923c;
const THIS_MONTH: u32 = 0xfbbf24;
const LATER: u32 = 0x94a3b8;

/// Colors days to expiration as they run out.
#[must_use]
pub fn default_dte_ramp() -> [DteStop<Rgba>; 4] {
    [
        (0, EXPIRED),
        (7, THIS_WEEK),
        (30, THIS_MONTH),
        (i64::MAX, LATER),
    ]
    .map(|(max_dte, color)| DteStop {
        max_dte,
        color: rgb(color),
    })
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ExpirationState {
    #[default]
    Available,
    /// A nonstandard contract. It can be chosen.
    Adjusted,
    Disabled,
}

/// Where an entry's days to expiration come from.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DteSource {
    /// Calendar days from today to the date.
    #[default]
    Date,
    /// The owner's number, or `None` when the owner does not know it.
    Owner(Option<i64>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Expiration {
    pub date: SharedString,
    /// Tells apart entries that share a date.
    pub key: SharedString,
    pub state: ExpirationState,
    pub note: Option<SharedString>,
    pub dte: DteSource,
}

impl Expiration {
    /// `date` is `YYYY-MM-DD`. Anything else is shown as given, without a day count.
    pub fn new(date: impl Into<SharedString>) -> Self {
        let date = date.into();
        Self {
            key: date.clone(),
            date,
            state: ExpirationState::default(),
            note: None,
            dte: DteSource::default(),
        }
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = key.into();
        self
    }

    #[must_use]
    pub fn state(mut self, state: ExpirationState) -> Self {
        self.state = state;
        self
    }

    #[must_use]
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Replaces the number computed from the date. `None` shows it as unknown.
    #[must_use]
    pub fn dte(mut self, dte: impl Into<Option<i64>>) -> Self {
        self.dte = DteSource::Owner(dte.into());
        self
    }
}

/// What a custom row renders from.
pub struct ExpirationRow<'a> {
    pub item: &'a Expiration,
    pub label: SharedString,
    pub dte: Option<i64>,
    pub dte_label: SharedString,
    pub dte_color: Option<Rgba>,
    pub selected: bool,
    pub active: bool,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PickerSize {
    Xs,
    Sm,
    #[default]
    Md,
}

pub(crate) struct PickerMetrics {
    pub height: f32,
    pub font_size: f32,
    pub padding_x: f32,
    pub button_width: f32,
}

impl PickerSize {
    pub(crate) fn metrics(self) -> PickerMetrics {
        let (height, font_size, padding_x, button_width) = match self {
            Self::Xs => (18., 10., 6., 16.),
            Self::Sm => (20., 11., 7., 16.),
            Self::Md => (22., 12., 8., 18.),
        };
        PickerMetrics {
            height,
            font_size,
            padding_x,
            button_width,
        }
    }
}

/// Builds the tooltip's names and values from an entry and its days to expiration.
type Describe = Rc<dyn Fn(&Expiration, Option<i64>) -> Vec<(SharedString, SharedString)>>;
type RowLabel = Rc<dyn Fn(&Expiration, Option<i64>) -> SharedString>;
type FormatDate = Rc<dyn Fn(&str) -> SharedString>;
type RenderRow = Rc<dyn Fn(ExpirationRow, &mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
pub struct DatePicker {
    id: ElementId,
    label: SharedString,
    value: Option<SharedString>,
    items: Vec<Expiration>,
    today: CalendarDate,
    on_change: OnRef<Expiration>,
    size: PickerSize,
    disabled: bool,
    placeholder: SharedString,
    empty_message: SharedString,
    none_selectable_message: SharedString,
    format_date: FormatDate,
    ramp: Option<Vec<DteStop<Rgba>>>,
    render_row: Option<RenderRow>,
    row_label: Option<RowLabel>,
    tooltip: Option<Describe>,
    open: Option<bool>,
    on_open_change: Option<On<bool>>,
    above: bool,
    popout_gap: Pixels,
}

/// `today` is the date in the exchange's calendar. The owner supplies it, so the count never
/// depends on this machine's time zone.
pub fn date_picker(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: Option<SharedString>,
    items: impl IntoIterator<Item = Expiration>,
    today: CalendarDate,
    on_change: impl Fn(&Expiration, &mut Window, &mut App) + 'static,
) -> DatePicker {
    DatePicker {
        id: id.into(),
        label: label.into(),
        value,
        items: items.into_iter().collect(),
        today,
        on_change: Rc::new(on_change),
        size: PickerSize::default(),
        disabled: false,
        placeholder: "Select".into(),
        empty_message: "No expirations".into(),
        none_selectable_message: "Nothing selectable".into(),
        format_date: Rc::new(|date| format_month_day(date).into()),
        ramp: None,
        render_row: None,
        row_label: None,
        tooltip: Some(Rc::new(|item, dte| {
            vec![
                ("Expires".into(), format_long_date(&item.date).into()),
                ("DTE".into(), format_dte(dte).into()),
            ]
        })),
        open: None,
        on_open_change: None,
        above: false,
        popout_gap: POPOUT_GAP,
    }
}

impl DatePicker {
    #[must_use]
    pub fn size(mut self, size: PickerSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shown when nothing is selected.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Shown for an empty ladder, and above one where every entry is disabled.
    #[must_use]
    pub fn messages(
        mut self,
        empty: impl Into<SharedString>,
        none_selectable: impl Into<SharedString>,
    ) -> Self {
        self.empty_message = empty.into();
        self.none_selectable_message = none_selectable.into();
        self
    }

    #[must_use]
    pub fn format_date(mut self, format: impl Fn(&str) -> SharedString + 'static) -> Self {
        self.format_date = Rc::new(format);
        self
    }

    /// Stops in order. The first match wins and the last one covers the rest. Custom colors are
    /// used as they are. The default ones darken where a light surface needs it.
    #[must_use]
    pub fn dte_ramp(mut self, ramp: impl IntoIterator<Item = DteStop<Rgba>>) -> Self {
        self.ramp = Some(ramp.into_iter().collect());
        self
    }

    /// Replaces the content of each row. The row keeps its state colors and behavior. GPUI cannot
    /// read the content aloud, so name it with [`Self::row_label`].
    #[must_use]
    pub fn render_row(
        mut self,
        render: impl Fn(ExpirationRow, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.render_row = Some(Rc::new(render));
        self
    }

    /// Replaces the spoken name of each row, which is its date, days and note.
    #[must_use]
    pub fn row_label(
        mut self,
        label: impl Fn(&Expiration, Option<i64>) -> SharedString + 'static,
    ) -> Self {
        self.row_label = Some(Rc::new(label));
        self
    }

    /// Replaces the lines in the trigger's tooltip.
    #[must_use]
    pub fn tooltip(
        mut self,
        lines: impl Fn(&Expiration, Option<i64>) -> Vec<(SharedString, SharedString)> + 'static,
    ) -> Self {
        self.tooltip = Some(Rc::new(lines));
        self
    }

    #[must_use]
    pub fn no_tooltip(mut self) -> Self {
        self.tooltip = None;
        self
    }

    /// Lets the owner decide when the ladder is open.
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

    /// Prefers opening above the trigger.
    #[must_use]
    pub fn above(mut self) -> Self {
        self.above = true;
        self
    }

    /// The space between the trigger and the ladder.
    #[must_use]
    pub fn popout_gap(mut self, gap: Pixels) -> Self {
        self.popout_gap = gap;
        self
    }
}

impl RenderOnce for DatePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let metrics = self.size.metrics();
        let today = self.today;
        let dte = |item: &Expiration| match item.dte {
            DteSource::Owner(days) => days,
            DteSource::Date => Some(CalendarDate::parse(&item.date)?.days_from(today)),
        };
        let format_date = self.format_date;
        let is_selected = |item: &Expiration| self.value.as_ref() == Some(&item.key);
        let rows: Rc<[ComboRow]> = self
            .items
            .iter()
            .map(|item| {
                let days = dte(item);
                let label = (self.row_label.as_ref()).map_or_else(
                    || {
                        let label = format!("{}, {}", format_date(&item.date), format_dte(days));
                        match &item.note {
                            Some(note) => format!("{label}, {note}").into(),
                            None => label.into(),
                        }
                    },
                    |name| name(item, days),
                );
                ComboRow {
                    key: item.key.clone(),
                    label,
                    title: None,
                    enabled: item.state != ExpirationState::Disabled,
                    selected: is_selected(item),
                }
            })
            .collect();
        let selected = self.items.iter().find(|item| is_selected(item)).cloned();
        let empty = selected.is_none();
        let text = match &selected {
            Some(item) => format_date(&item.date),
            None => self.placeholder,
        };
        let items: Rc<[Expiration]> = self.items.into();
        let (committed, on_change) = (items.clone(), self.on_change);
        let spec = ComboSpec {
            keys: Default::default(),
            match_trigger_width: false,
            consume_outside_press: false,
            occlude_backdrop: false,
            round_offset: false,
            scroll_panel: false,
            scrollbar: None,
            anchor_insets: Default::default(),
            independent_hover: false,
            id: self.id,
            label: self.label,
            value: text.clone(),
            selected: self.value.clone(),
            rows: rows.clone(),
            disabled: self.disabled,
            is_menu: false,
            placement: if self.above {
                Placement::AboveStart
            } else {
                Placement::BelowStart
            },
            popout_gap: Some(self.popout_gap),
            controlled_open: self.open,
            on_open_change: self.on_open_change,
            on_commit: Rc::new(move |index, window, cx| on_change(&committed[index], window, cx)),
        };
        let lines = selected
            .zip(self.tooltip)
            .map(|(item, lines)| lines(&item, dte(&item)))
            .unwrap_or_default();
        let description = describe_entries(&lines);
        let surface = theme(window, cx).surface.into();
        let legible = move |color| readable(color, surface).to_rgb();
        let ramp = self.ramp.unwrap_or_else(|| {
            let mut ramp = default_dte_ramp();
            for stop in &mut ramp {
                stop.color = legible(stop.color);
            }
            ramp.to_vec()
        });
        let render_row = self.render_row;
        let (empty_message, none_message) = (self.empty_message, self.none_selectable_message);

        combobox(
            spec,
            window,
            cx,
            |view, _, _| {
                let open = view.open;
                let pill = div()
                    .flex()
                    .items_center()
                    .h(px(metrics.height))
                    .px(px(metrics.padding_x))
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.surface_2)
                    .text_size(px(metrics.font_size))
                    .font_weight(if empty {
                        FontWeight::NORMAL
                    } else {
                        FontWeight::BOLD
                    })
                    .text_color(if empty { palette.muted } else { palette.text })
                    .whitespace_nowrap()
                    .child(text);
                // The control itself has the description, since it has focus.
                kv_tooltip("details", lines, pill)
                    .pointer_only()
                    .disabled(open)
                    .into_any_element()
            },
            |view, window, cx| {
                let message = |text: SharedString| {
                    div()
                        .px(px(ROW_PADDING_X))
                        .py(px(ROW_PADDING_Y))
                        .text_size(px(metrics.font_size))
                        .text_color(palette.muted)
                        .child(text)
                        .into_any_element()
                };
                let notice = if items.is_empty() {
                    Some(message(empty_message))
                } else if rows.iter().all(|row| !row.enabled) {
                    Some(message(none_message))
                } else {
                    None
                };
                let rows = items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        let disabled = item.state == ExpirationState::Disabled;
                        let adjusted = item.state == ExpirationState::Adjusted;
                        let days = dte(item);
                        let data = ExpirationRow {
                            item,
                            label: format_date(&item.date),
                            dte: days,
                            dte_label: format_dte(days).into(),
                            dte_color: dte_color(days, &ramp).filter(|_| !disabled),
                            selected: rows[index].selected,
                            active: view.active == Some(index),
                            index,
                        };
                        let (selected, active) = (data.selected, data.active);
                        let content = match &render_row {
                            Some(render) => render(data, window, cx),
                            None => row(rtl)
                                .flex_1()
                                .items_center()
                                .gap(px(ROW_GAP))
                                .child(div().font_weight(FontWeight::BOLD).child(data.label))
                                .when_some(item.note.clone(), |row, note| {
                                    row.child(
                                        div()
                                            .max_w(px(NOTE_MAX_WIDTH))
                                            .truncate()
                                            .when(adjusted, |note| {
                                                note.text_color(legible(rgb(ADJUSTED_NOTE)))
                                            })
                                            .child(note),
                                    )
                                })
                                .child(div().flex_1())
                                .child(
                                    div()
                                        .when_some(data.dte_color, |days, color| {
                                            days.text_color(color)
                                        })
                                        .child(data.dte_label),
                                )
                                .into_any_element(),
                        };
                        row(rtl)
                            .relative()
                            .items_center()
                            .px(px(ROW_PADDING_X))
                            .py(px(ROW_PADDING_Y))
                            .text_size(px(metrics.font_size))
                            .whitespace_nowrap()
                            .when(adjusted, |row| row.bg(rgba(ADJUSTED_ROW)))
                            .when(active, |row| row.bg(palette.text.opacity(ROW_HOVER)))
                            .when(selected, |row| {
                                row.bg(palette.accent.opacity(SELECTED_TINT)).child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .w(px(SELECTED_RAIL))
                                        .map(
                                            |rail| if rtl { rail.right_0() } else { rail.left_0() },
                                        )
                                        .bg(palette.accent),
                                )
                            })
                            .when(selected && active, |row| {
                                row.bg(palette.accent.opacity(SELECTED_TINT + PRESSED_OPACITY))
                            })
                            .when(disabled, |row| {
                                row.opacity(DISABLED_OPACITY).cursor_not_allowed()
                            })
                            .child(content)
                    })
                    .collect();
                ComboList {
                    panel_style: None,
                    surface: div()
                        .min_w(px(LIST_MIN_WIDTH))
                        .max_h(px(LIST_MAX_HEIGHT))
                        .py(px(LIST_PADDING)),
                    notice,
                    rows,
                }
            },
        )
        .when(!description.is_empty(), |root| {
            root.aria_description(description)
        })
        .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
        .when(self.disabled, |root| {
            root.opacity(DISABLED_OPACITY).cursor_not_allowed()
        })
    }
}
