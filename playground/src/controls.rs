//! Every control for choosing, editing and disclosing values, with a log of what each reports.

use crate::log::EventLog;
use cujuju_core::{
    chips::{ChipMode, ChipOption},
    date::CalendarDate,
    hold::{HoldConfig, HoldTrigger},
    number::{CommitMode, NumberSpec},
};
use cujuju_ui::{
    TriState, TriStateSelection,
    controls::{
        CheckboxStyle, ChipIndicator, ChipTab, CollapsibleVariant, ColorPicker, CompactColorPicker,
        EditableItem, Expiration, ExpirationState, HoldAction, HoldShape, NumberLayout,
        NumberSegment, PickerSize, PressEffect, SegRole, SegStyle, SelectOption, SelectStyle,
        ShortcutEvent, SwatchStyle, TextDirection, ToggleAppearance, button_from, checkbox,
        chip_flyout, collapsible, color_swatch, date_picker, editable_list_flyout,
        editable_list_row, hold_indicator, keycap, number_picker, pill_toggle, seg_button,
        seg_group, select_flyout, shortcut_recorder, tri_state_chip,
    },
    hooks::FocusScrollExt,
    theme::theme,
};
use gpui::{
    AnyElement, AnyView, App, Context, Div, Entity, FocusHandle, FontWeight, SharedString,
    Stateful, StyleRefinement, Task, Window, div, prelude::*, px,
};
use serde::Serialize;
use std::{collections::BTreeMap, time::Duration};

const PAGE_SIZE: usize = 24;
const LOAD_TIME: Duration = Duration::from_millis(500);
const SAVE_TIME: Duration = Duration::from_millis(600);
const CHECKED_ROW: &str = "Momentum";
const COUNTED_ROW: &str = "Gap and go";
const HOLD_TIME: Duration = Duration::from_millis(1500);
const HOLD_STAGE: Duration = Duration::from_millis(700);
const HOVER_TIME: Duration = Duration::from_millis(900);
const HOLD_RADIUS: f32 = 6.;
const CARD_MIN_WIDTH: f32 = 340.;
/// Saving this name fails, to show that the typed text stays.
const REFUSED_NAME: &str = "fail";
const TODAY: (i32, u8, u8) = (2026, 7, 20);
const TAGS: [(&str, &[&str]); 3] = [
    ("Trend", &["Breakout", "Pullback", "Reversal", "Range"]),
    ("News", &["Earnings", "Guidance", "Merger", "Upgrade"]),
    ("Risk", &["Halted", "Low float", "Hard to borrow"]),
];
const EXPIRATIONS: [&str; 6] = [
    "2026-07-20",
    "2026-07-24",
    "2026-07-31",
    "2026-08-21",
    "2026-12-18",
    "2027-01-15",
];

pub fn demo(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Controls::new(window, cx)).into()
}

struct Controls {
    focus: FocusHandle,
    scroll: gpui::ScrollHandle,
    chips: BTreeMap<&'static str, TriState>,
    tags: TriStateSelection,
    symbols: TriStateSelection,
    query: String,
    tab: SharedString,
    symbols_shown: usize,
    loading: bool,
    load: Option<Task<()>>,
    order_type: SharedString,
    expiration: Option<SharedString>,
    numbers: BTreeMap<&'static str, f64>,
    side: &'static str,
    toggles: BTreeMap<&'static str, bool>,
    holds: [Entity<HoldAction>; 3],
    rows: Vec<EditableItem>,
    checked: bool,
    recording: bool,
    shortcut: Vec<String>,
    highlight: bool,
    picker: Entity<ColorPicker>,
    color: &'static str,
    lists: Vec<EditableItem>,
    active_list: SharedString,
    lists_open: bool,
    created: usize,
    log: Entity<EventLog>,
}

impl Controls {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let log = cx.new(|_| EventLog::default());
        cx.observe(&log, |_, _, cx| cx.notify()).detach();
        let staged = HoldConfig {
            stages: vec![HOLD_STAGE],
            ..HoldConfig::new(HOLD_TIME)
        };
        let hover = HoldConfig {
            trigger: HoldTrigger::Hover,
            ..HoldConfig::new(HOVER_TIME)
        };
        let holds = [
            ("circle", HoldConfig::new(HOLD_TIME)),
            ("staged", staged),
            ("hover", hover),
        ]
        .map(|(name, config)| {
            let (done, stage, cancel) = (log.clone(), log.clone(), log.clone());
            let hold = cx.new(|cx| {
                HoldAction::new(config, window, cx, move |_, cx| {
                    done.update(cx, |log, cx| log.record("hold complete", name, cx));
                })
                .cancel_pointer_on_keydown()
                .on_stage(move |index, _, cx| {
                    stage.update(cx, |log, cx| log.record("hold stage", index, cx));
                })
                .on_cancel(move |_, cx| {
                    cancel.update(cx, |log, cx| log.record("hold cancel", name, cx));
                })
            });
            cx.observe(&hold, |_, _, cx| cx.notify()).detach();
            hold
        });
        let mut tags = TriStateSelection::default();
        tags.set("Breakout", TriState::Included);
        tags.set("Halted", TriState::Excluded);
        let panel = cx.new(|cx| {
            CompactColorPicker::new("#fa7815", window, cx)
                .with_saved(vec![cujuju_core::color::Rgb::from_hex(0x6366f1)])
        });
        let picker = cx.new(|cx| ColorPicker::with_panel(panel, window, cx));
        cx.observe(&picker, |_, _, cx| cx.notify()).detach();
        Self {
            picker,
            focus,
            scroll: crate::page_scroll(cx),
            chips: BTreeMap::from([("Strike", TriState::Excluded), ("Cut", TriState::Excluded)]),
            tags,
            symbols: TriStateSelection::default(),
            query: String::new(),
            tab: "large".into(),
            symbols_shown: PAGE_SIZE,
            loading: false,
            load: None,
            order_type: "limit".into(),
            expiration: Some(EXPIRATIONS[1].into()),
            numbers: BTreeMap::from([("quantity", 100.), ("limit", 12.5), ("offset", 1.)]),
            side: "buy",
            toggles: BTreeMap::from([("alerts", true), ("visible", true)]),
            holds,
            rows: [CHECKED_ROW, COUNTED_ROW, "Mean reversion"]
                .map(|name| EditableItem::new(name, name))
                .into(),
            checked: true,
            recording: false,
            shortcut: vec!["Ctrl".into(), "H".into()],
            highlight: true,
            color: "Blue",
            lists: ["Watchlist", "Earnings", "Swing", "Archive"]
                .map(|name| EditableItem::new(name, name))
                .into(),
            active_list: "Watchlist".into(),
            lists_open: false,
            created: 0,
            log,
        }
    }

    fn record(&self, name: &'static str, value: impl Serialize, cx: &mut Context<Self>) {
        self.log.update(cx, |log, cx| log.record(name, value, cx));
        cx.notify();
    }

    fn reload(&mut self, shown: usize, cx: &mut Context<Self>) {
        self.loading = true;
        let timer = cx.background_executor().timer(LOAD_TIME);
        self.load = Some(cx.spawn(async move |view, cx| {
            timer.await;
            view.update(cx, |view, cx| {
                (view.loading, view.symbols_shown) = (false, shown);
                view.record("symbols shown", shown, cx);
            })
            .ok();
        }));
        cx.notify();
    }

    fn save(name: &str, cx: &App) -> Task<bool> {
        let (timer, saved) = (
            cx.background_executor().timer(SAVE_TIME),
            name != REFUSED_NAME,
        );
        cx.spawn(async move |_| {
            timer.await;
            saved
        })
    }

    fn number(
        &self,
        id: &'static str,
        label: &'static str,
        spec: NumberSpec,
        cx: &mut Context<Self>,
    ) -> cujuju_ui::controls::NumberPicker {
        let view = cx.entity();
        number_picker(id, label, self.numbers[id], spec, move |value, _, cx| {
            view.update(cx, |view, cx| {
                view.numbers.insert(id, value);
                view.record(id, value, cx);
            });
        })
    }

    fn toggle(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> cujuju_ui::controls::PillToggle {
        let view = cx.entity();
        let on = self.toggles.get(id).copied().unwrap_or_default();
        pill_toggle(id, label, on, move |_, cx| {
            view.update(cx, |view, cx| {
                view.toggles.insert(id, !on);
                view.record(id, !on, cx);
            });
        })
    }

    fn chip_card(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let looks = [
            ("Hatch", ChipIndicator::Hatch),
            ("Glyph", ChipIndicator::Glyph),
            ("Strike", ChipIndicator::Strike),
            ("Cut", ChipIndicator::Cut),
            ("Marks", ChipIndicator::Marks),
            ("Badge", ChipIndicator::Badge),
            ("Rail", ChipIndicator::Rail),
            ("Tint", ChipIndicator::Tint),
        ]
        .map(|(name, indicator)| {
            let state = self.chips.get(name).copied().unwrap_or_default();
            let view = cx.entity();
            tri_state_chip(name, name, state, move |next, _, cx| {
                view.update(cx, |view, cx| {
                    view.chips.insert(name, *next);
                    view.record("chip", format!("{name} {next:?}"), cx);
                });
            })
            .indicator(indicator)
        });
        let disabled =
            tri_state_chip("disabled", "Disabled", TriState::Included, |_, _, _| {}).disabled(true);

        let tag_options = TAGS.iter().flat_map(|(group, tags)| {
            (tags.iter()).map(move |tag| ChipOption::new(*tag, *tag).group(*group))
        });
        let view = cx.entity();
        let tags = chip_flyout("tags", "Tags", self.tags.clone(), tag_options, {
            move |selection, _, cx| {
                view.update(cx, |view, cx| {
                    view.tags = selection;
                    let counts = (view.tags.included(), view.tags.excluded());
                    view.record("tags", counts, cx);
                });
            }
        });

        let query = self.query.to_uppercase();
        let all: Vec<String> = (0..PAGE_SIZE * 4)
            .map(|index| {
                let letter = |n: usize| char::from(b'A' + u8::try_from(n % 26).unwrap_or_default());
                let head = if self.tab == "large" { 'L' } else { 'S' };
                format!("{head}{}{}", letter(index / 26 + index), letter(index * 7))
            })
            .filter(|symbol| symbol.contains(&query))
            .collect();
        let more = all.len() > self.symbols_shown;
        let options = all
            .into_iter()
            .take(self.symbols_shown)
            .map(|symbol| ChipOption::new(symbol.clone(), symbol));
        let known: Vec<_> = (self.symbols.included().iter())
            .map(|symbol| ChipOption::new(symbol.clone(), symbol.clone()))
            .collect();
        let [change, search, load, tab] = std::array::from_fn(|_| cx.entity());
        let symbols = chip_flyout(
            "symbols",
            "Symbols",
            self.symbols.clone(),
            options,
            move |selection, _, cx| {
                change.update(cx, |view, cx| {
                    view.symbols = selection;
                    let included = view.symbols.included();
                    view.record("symbols", included, cx);
                });
            },
        )
        .mode(ChipMode::Multi)
        .show_active(known)
        .loading(self.loading)
        .search(self.query.clone(), move |text, _, cx| {
            search.update(cx, |view, cx| {
                view.query = text.to_owned();
                view.reload(PAGE_SIZE, cx);
            });
        })
        .tabs(
            [
                ChipTab::new("large", "Large cap"),
                ChipTab::new("small", "Small cap"),
            ],
            Some(self.tab.clone()),
            move |id, _, cx| {
                tab.update(cx, |view, cx| {
                    view.tab = id.clone();
                    view.record("tab", id.to_string(), cx);
                    view.reload(PAGE_SIZE, cx);
                });
            },
        )
        .when(more, |flyout| {
            flyout.on_load_more(move |_, cx| {
                load.update(cx, |view, cx| {
                    view.reload(view.symbols_shown + PAGE_SIZE, cx)
                });
            })
        });
        card("Chips and chip panels", window, cx)
            .child(line().children(looks).child(disabled))
            .child(line().child(tags).child(symbols))
    }

    fn value_card(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let palette = theme(window, cx);
        let order_types = [
            ("market", "Market"),
            ("limit", "Limit"),
            ("stop", "Stop"),
            ("stop-limit", "Stop limit"),
            ("trailing", "Trailing stop"),
            ("moc", "Market on close"),
        ]
        .map(|(value, label)| SelectOption::new(value, label).disabled(value == "moc"));
        let order_type = select_flyout(
            "order-type",
            "Order type",
            Some(self.order_type.clone()),
            order_types,
            move |value, _, cx| {
                view.update(cx, |view, cx| {
                    view.order_type = value.clone();
                    view.record("order type", value.to_string(), cx);
                });
            },
        )
        .anchor_insets(gpui::Edges::all(px(1.)))
        .match_trigger_width()
        .scroll_panel()
        .cycle_tab()
        .occlude_backdrop()
        .round_offset()
        .truncate_labels()
        .with_style(SelectStyle {
            disabled_opacity: Some(0.45),
            hide_focus_when_open: true,
            active_only: true,
            row_hover: Some(
                StyleRefinement::default()
                    .bg(palette.border)
                    .text_color(palette.text),
            ),
            trigger: StyleRefinement::default()
                .h(px(32.))
                .rounded(px(8.))
                .text_size(px(12.)),
            panel: StyleRefinement::default().rounded(px(12.)),
            active: StyleRefinement::default()
                .bg(palette.accent)
                .text_color(palette.bg),
            ..Default::default()
        });
        let (year, month, day) = TODAY;
        let expiration = CalendarDate::new(year, month, day).map(|today| {
            let view = cx.entity();
            let items = EXPIRATIONS.map(|date| {
                let item = Expiration::new(date);
                match date {
                    "2026-07-31" => item.note("Weekly"),
                    "2026-12-18" => item.state(ExpirationState::Disabled),
                    _ => item,
                }
            });
            date_picker(
                "expiration",
                "Expiration",
                self.expiration.clone(),
                items,
                today,
                move |item, _, cx| {
                    view.update(cx, |view, cx| {
                        view.expiration = Some(item.key.clone());
                        view.record("expiration", item.key.to_string(), cx);
                    });
                },
            )
        });
        let quantity = NumberSpec {
            min: 1.,
            max: 10_000.,
            step: 10.,
            ..NumberSpec::default()
        };
        let price = NumberSpec {
            min: 0.,
            max: 500.,
            step: 0.05,
            ..NumberSpec::default()
        };
        let offset = NumberSpec {
            min: -5.,
            max: 5.,
            step: 1.,
            exclude_zero: true,
            ..NumberSpec::default()
        };
        let half = NumberSegment::new("half", "½", "Halve", |api, window, cx| {
            api.set_value(api.value / 2., window, cx);
        });
        card("Pickers", window, cx)
            .child(line().child(order_type).children(expiration))
            .child(
                line()
                    .child(
                        self.number("quantity", "Quantity", quantity, cx)
                            .segments([half])
                            .reset_to(100.),
                    )
                    .child(
                        self.number("limit", "Limit price", price, cx)
                            .layout(NumberLayout::DecValueInc)
                            .size(PickerSize::Sm),
                    )
                    .child(
                        self.number("offset", "Strike offset", offset, cx)
                            .collapsible()
                            .commit_mode(CommitMode::Finish)
                            .show_range(),
                    ),
            )
    }

    fn shortcut_card(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(window, cx);
        let button = div()
            .id("shortcut")
            .flex()
            .items_center()
            .gap_1()
            .rounded_md()
            .p_2()
            .border_1()
            .border_color(t.border)
            .focus_visible(move |s| s.border_color(t.accent))
            .aria_description(if self.recording {
                "Press keys".to_owned()
            } else {
                self.shortcut.join(" + ")
            })
            .when(self.recording, |button| {
                button.bg(t.surface_2).child("Press keys…")
            })
            .when(!self.recording, |button| {
                button.children(self.shortcut.iter().map(|s| {
                    keycap(s.clone()).with_style(StyleRefinement::default().rounded(px(4.)))
                }))
            });
        let view = cx.weak_entity();
        let recorder = shortcut_recorder(
            button_from(button, "Edit shortcut"),
            self.recording,
            move |event, _, cx| {
                view.update(cx, |this, cx| {
                    match event {
                        ShortcutEvent::Start => this.recording = true,
                        ShortcutEvent::Cancel => this.recording = false,
                        ShortcutEvent::Key(key) => {
                            let m = key.modifiers();
                            let mut parts: Vec<_> = [
                                (m.control, "Ctrl"),
                                (m.alt, "Alt"),
                                (m.shift, "Shift"),
                                (
                                    m.platform,
                                    if cfg!(target_os = "macos") {
                                        "Cmd"
                                    } else {
                                        "Super"
                                    },
                                ),
                            ]
                            .into_iter()
                            .filter(|(held, _)| *held)
                            .map(|(_, name)| name.to_owned())
                            .collect();
                            parts.push(key.key().to_uppercase());
                            this.record("shortcut", parts.join(" + "), cx);
                            this.shortcut = parts;
                            this.recording = false;
                        }
                    }
                    cx.notify();
                })
                .ok();
            },
        );
        card("Shortcut recorder", window, cx).child(line().child(recorder).child(note(
            "Click to edit · Esc to cancel",
            window,
            cx,
        )))
    }

    fn swatch_card(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(window, cx);
        let swatches = [
            ("Blue", Some(t.accent)),
            ("Green", Some(t.green)),
            ("Red", Some(t.red)),
            ("No fill", None),
        ];
        let choices = seg_group("ink", "Ink color")
            .role(SegRole::Radio)
            .buttons(swatches.map(|(name, color)| {
                let active = self.color == name;
                let view = cx.weak_entity();
                seg_button(name, name)
                    .active(active)
                    .height(36.)
                    .padding_x(5.)
                    .content(
                        color_swatch(color.map(Into::into), active).with_style(SwatchStyle {
                            selected: StyleRefinement::default().border_color(t.text),
                            ..Default::default()
                        }),
                    )
                    .on_click(move |_, cx| {
                        view.update(cx, |this, cx| {
                            this.color = name;
                            this.record("color", name, cx);
                        })
                        .ok();
                    })
            }));
        let view = cx.weak_entity();
        let check = checkbox(
            "highlight",
            "Highlight",
            self.highlight,
            move |checked, _, cx| {
                view.update(cx, |this, cx| {
                    this.highlight = checked;
                    this.record("highlight", checked, cx);
                })
                .ok();
            },
        )
        .with_style(CheckboxStyle {
            base: StyleRefinement::default()
                .gap_2()
                .text_sm()
                .rounded_sm()
                .p_1(),
            hover: StyleRefinement::default().bg(t.surface_2),
            ..Default::default()
        })
        .into_div(window, cx)
        .child("Highlight");
        card("Color swatches", window, cx)
            .child(line().child(choices).child(check))
            .child(
                line()
                    .child("Color picker")
                    .child(self.picker.clone())
                    .child(self.picker.read(cx).value(cx).to_owned()),
            )
    }

    fn switch_card(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let palette = theme(window, cx);
        let side = seg_group("side", "Side")
            .with_style(SegStyle {
                hover: Some(StyleRefinement::default().bg(palette.border)),
                focus_visible: Some(StyleRefinement::default().border_color(palette.accent)),
                tooltip: Some(StyleRefinement::default().rounded(px(8.))),
                active: StyleRefinement::default()
                    .bg(palette.accent)
                    .border_color(palette.accent)
                    .text_color(palette.bg),
                ..Default::default()
            })
            .role(SegRole::Radio)
            .options(
                &self.side,
                [
                    ("buy", seg_button("buy", "Buy")),
                    (
                        "sell",
                        seg_button("sell", "Sell").title("Close or sell short"),
                    ),
                    ("none", seg_button("none", "Neither").disabled(true)),
                ],
                move |side, _, cx| {
                    view.update(cx, |view, cx| {
                        view.side = side;
                        view.record("side", side, cx);
                    });
                },
            );
        let loading = pill_toggle("loading", "Loading", true, |_, _| {}).loading(true);
        let mixed = pill_toggle("mixed", "Mixed", false, |_, _| {}).indeterminate(true);
        let disabled = pill_toggle("off", "Disabled", false, |_, _| {}).disabled(true);
        card("Segments and toggles", window, cx)
            .child(line().child(side))
            .child(
                line()
                    .child(
                        self.toggle("alerts", "Alerts", cx)
                            .press_effect(PressEffect::Scale),
                    )
                    .child(
                        self.toggle("visible", "Visible", cx)
                            .appearance(ToggleAppearance::Eye),
                    )
                    .child(mixed)
                    .child(loading)
                    .child(disabled)
                    .child(self.toggle("rtl", "Right to left", cx))
                    .child(note("Right to left", window, cx)),
            )
    }

    fn hold_card(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let palette = theme(window, cx);
        let shapes = [HoldShape::Circle, HoldShape::Rect, HoldShape::Bar];
        let labels = ["Hold", "Two stages", "Hover"];
        let buttons = (self.holds.iter().zip(shapes).zip(labels)).map(|((hold, shape), label)| {
            let progress = hold.read(cx).progress();
            let indicator = hold_indicator(progress, palette.accent).shape(shape);
            div()
                .id(label)
                .debug_selector(move || label.into())
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(px(HOLD_RADIUS))
                .border_1()
                .border_color(palette.border)
                .bg(palette.surface_2)
                .map(|button| HoldAction::target(hold, button))
                .map(|button| match shape {
                    HoldShape::Circle => button.child(indicator.sized(16., 16.)),
                    _ => button.child(indicator.parent_border(1., HOLD_RADIUS)),
                })
                .child(label)
        });
        card("Hold actions", window, cx).child(line().children(buttons))
    }

    fn section_card(window: &Window, cx: &App) -> Div {
        card("Collapsible sections", window, cx)
            .child(
                collapsible("filters", "Filters", |_, _| {
                    div()
                        .p_2()
                        .child("The heading and its content animate together.")
                })
                .count(3)
                .animated(),
            )
            .child(
                collapsible("details", "Details", |_, _| {
                    div().p_2().child("This panel starts closed.")
                })
                .variant(CollapsibleVariant::Panel)
                .default_open(false)
                .animated(),
            )
    }

    fn rename_in(
        items: fn(&mut Self) -> &mut Vec<EditableItem>,
        id: SharedString,
        name: &str,
        view: Entity<Self>,
        cx: &mut App,
    ) -> Task<bool> {
        let (saving, name) = (Self::save(name, cx), SharedString::from(name.to_owned()));
        cx.spawn(async move |cx| {
            let saved = saving.await;
            view.update(cx, |view, cx| {
                if saved && let Some(item) = items(view).iter_mut().find(|item| item.id == id) {
                    item.name = name.clone();
                }
                let result = if saved { "saved" } else { "refused" };
                view.record("rename", format!("{name} {result}"), cx);
            });
            saved
        })
    }

    fn list_card(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let palette = theme(window, cx);
        let count = self.rows.len();
        let rows = self.rows.iter().enumerate().map(|(index, item)| {
            let [rename, delete, moved, toggled] = std::array::from_fn(|_| cx.entity());
            let (rename_id, delete_id) = (item.id.clone(), item.id.clone());
            editable_list_row(item.id.clone(), item.name.clone())
                .on_rename(move |name, _, cx| {
                    let id = rename_id.clone();
                    Self::rename_in(|view| &mut view.rows, id, name, rename.clone(), cx)
                })
                .on_delete(move |_, cx| {
                    delete.update(cx, |view, cx| {
                        view.rows.retain(|item| item.id != delete_id);
                        view.record("delete", delete_id.to_string(), cx);
                    });
                    Task::ready(())
                })
                .reorder("rows", index, count, move |from, to, _, cx| {
                    moved.update(cx, |view, cx| {
                        let item = view.rows.remove(from);
                        view.rows.insert(to, item);
                        view.record("move", (from, to), cx);
                    });
                })
                .when(item.id == CHECKED_ROW, |row| {
                    row.checkbox(self.checked, false, move |checked, _, cx| {
                        toggled.update(cx, |view, cx| {
                            view.checked = checked;
                            view.record("checked", checked, cx);
                        });
                    })
                })
                .when(item.id == COUNTED_ROW, |row| {
                    row.trailing("3").info("Drag, or Alt with an arrow key")
                })
        });
        let rows = div().flex().flex_col().children(rows);

        let views: [_; 6] = std::array::from_fn(|_| cx.entity());
        let [trigger, dismiss, activate, rename, delete, create] = views;
        let moved = cx.entity();
        let button =
            crate::button("lists", "Lists", palette, self.lists_open).on_click(move |_, _, cx| {
                trigger.update(cx, |view, cx| {
                    view.lists_open = !view.lists_open;
                    cx.notify();
                });
            });
        let active = self.active_list.clone();
        let lists = editable_list_flyout(
            "lists-panel",
            "Lists",
            button,
            self.lists_open,
            self.lists.clone(),
            move |_, cx| {
                dismiss.update(cx, |view, cx| {
                    view.lists_open = false;
                    view.record("lists", "dismissed", cx);
                });
            },
        )
        .empty_message("No lists")
        .on_activate(move |item, _, cx| {
            activate.update(cx, |view, cx| {
                view.active_list = item.id.clone();
                view.record("list", item.name.to_string(), cx);
            });
        })
        .on_rename(move |item, name, _, cx| {
            let id = item.id.clone();
            Self::rename_in(|view| &mut view.lists, id, name, rename.clone(), cx)
        })
        .on_delete(move |item, _, cx| {
            delete.update(cx, |view, cx| {
                view.lists.retain(|list| list.id != item.id);
                view.record("delete list", item.name.to_string(), cx);
            });
            Task::ready(())
        })
        .on_create(move |name, _, cx| {
            let (saving, view) = (Self::save(name, cx), create.clone());
            let name = SharedString::from(name.to_owned());
            cx.spawn(async move |cx| {
                let saved = saving.await;
                view.update(cx, |view, cx| {
                    if saved {
                        view.created += 1;
                        let id = format!("created-{}", view.created);
                        view.lists.push(EditableItem::new(id, name.clone()));
                    }
                    view.record("create", (name.to_string(), saved), cx);
                });
                saved
            })
        })
        .create_label("New list")
        .on_move(move |from, to, _, cx| {
            moved.update(cx, |view, cx| {
                let item = view.lists.remove(from);
                view.lists.insert(to, item);
                view.record("move list", (from, to), cx);
            });
        })
        .configure(move |item, row| {
            let row = row.active(item.id == active);
            if item.id == "Archive" {
                row.no_rename().no_delete()
            } else {
                row
            }
        });
        card("Editable lists", window, cx)
            .child(rows)
            .child(line().child(lists).child(note(
                "Saving the name \"fail\" is refused.",
                window,
                cx,
            )))
    }
}

fn line() -> Div {
    div().flex().flex_wrap().items_center().gap_3()
}

fn note(text: &'static str, window: &Window, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(theme(window, cx).muted)
        .child(text)
}

fn card(title: &'static str, window: &Window, cx: &App) -> Div {
    let palette = theme(window, cx);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(CARD_MIN_WIDTH))
        .gap_3()
        .p_4()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .bg(palette.surface)
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.muted)
                .child(title),
        )
}

fn heading(window: &Window, cx: &App) -> Stateful<Div> {
    crate::heading("Controls").text_color(theme(window, cx).text)
}

impl Render for Controls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rtl = self.toggles.get("rtl").copied().unwrap_or_default();
        let direction = if rtl {
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        };
        if cx.try_global::<TextDirection>() != Some(&direction) {
            cx.set_global(direction);
        }
        let cards: [AnyElement; 8] = [
            self.chip_card(window, cx).into_any_element(),
            self.value_card(window, cx).into_any_element(),
            self.switch_card(window, cx).into_any_element(),
            self.hold_card(window, cx).into_any_element(),
            Self::section_card(window, cx).into_any_element(),
            self.list_card(window, cx).into_any_element(),
            self.shortcut_card(window, cx).into_any_element(),
            self.swatch_card(window, cx).into_any_element(),
        ];
        div()
            .id("controls-page")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(heading(window, cx))
            .child(div().flex().flex_wrap().gap_4().children(cards))
            .child(self.log.clone())
            .follow_focus(&self.scroll)
    }
}

#[gpui::test]
fn captures_can_measure_the_whole_page(cx: &mut gpui::TestAppContext) {
    cx.update(crate::bind_keys);
    let (_, ref mut cx) = cx.add_window_view(Controls::new);
    cx.simulate_resize(gpui::size(px(crate::DEMO_WIDTH), px(crate::DEMO_HEIGHT)));
    cx.run_until_parked_with_frame();
    let hidden = cx.update(|_, cx| crate::page_scroll(cx).max_offset().y);
    assert!(hidden > px(0.));
}

#[gpui::test]
fn the_page_reports_what_its_controls_do(cx: &mut gpui::TestAppContext) {
    cx.update(crate::bind_keys);
    let (view, ref mut cx) = cx.add_window_view(Controls::new);
    cx.simulate_resize(gpui::size(px(1200.), px(2400.)));
    cx.run_until_parked_with_frame();
    for (selector, expected) in [("number-inc", "limit"), ("lists", "")] {
        let at = cx.debug_bounds(selector).unwrap().center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked_with_frame();
        view.read_with(cx, |view, cx| {
            let events = view.log.read(cx).events();
            let last = events.first().map_or("", |(name, _)| *name);
            assert!(expected.is_empty() || last == expected, "{events:?}");
        });
    }
    cx.run_frame();
    assert!(cx.debug_bounds("list-panel").is_some());
}
