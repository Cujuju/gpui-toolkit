use crate::{button, log::EventLog, setting};
use cujuju_core::settings::Setting;
use cujuju_ui::dock::{
    Appearance, Badge, Density, Dock, DockLook, DockPanel, DockViewEvent, PanelLook,
};
use cujuju_ui::hooks::FocusScrollExt;
use cujuju_ui::input::TextInput;
use cujuju_ui::theme::{Theme, theme};
use cujuju_workspace::dock::{
    DefaultSize, DockEvent, DockMode, DockOptions, DockSettings, OpenPolicy, Orientation,
    PanelSpec, RailOverflow, RailSide,
};
use gpui::{
    AnyElement, App, Context, Entity, IntoElement, Role, ScrollHandle, Window, div, prelude::*, px,
    rgb,
};

const DOCK_PX: f32 = 420.;
const NESTED_PANELS: [&str; 2] = ["Appearance", "Shortcuts"];

struct PanelInfo {
    id: &'static str,
    title: &'static str,
    rail: &'static str,
    icon: &'static str,
    rows: usize,
}

const PANELS: [PanelInfo; 8] = [
    info("explorer", "Solution Explorer", "Explorer", "▤", 10),
    info("properties", "Properties", "Properties", "≡", 12),
    info("search", "Search results", "Search", "⌕", 6),
    info("output", "Output", "Output", "▷", 14),
    info("problems", "Problems", "Problems", "!", 4),
    info("watch", "Watch", "Watch", "◉", 5),
    info("history", "History", "History", "↺", 9),
    info("notes", "Notes", "Notes", "✎", 3),
];

const fn info(
    id: &'static str,
    title: &'static str,
    rail: &'static str,
    icon: &'static str,
    rows: usize,
) -> PanelInfo {
    PanelInfo {
        id,
        title,
        rail,
        icon,
        rows,
    }
}

/// Panel content with state that must survive closing, floating, docking and detaching.
struct Body {
    title: &'static str,
    rows: usize,
    clicks: usize,
    note: Entity<TextInput>,
}

impl Render for Body {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let clicks = format!("Clicked {} times", self.clicks);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .text_xs()
            .child(
                div()
                    .id("count")
                    .debug_selector(|| format!("count-{}", self.title))
                    .role(Role::Button)
                    .aria_label(clicks.clone())
                    .focusable()
                    .tab_stop(true)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(t.surface_2)
                    .cursor_pointer()
                    .focus_visible(|style| style.underline())
                    .child(
                        div()
                            .debug_selector(|| format!("clicks-{}", self.clicks))
                            .child(clicks),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    }))
                    .reveal_on_focus(),
            )
            .child(self.note.clone())
            .children((1..=self.rows).map(|row| {
                div()
                    .text_color(t.muted)
                    .child(format!("{} item {row}", self.title))
            }))
    }
}

fn body(title: &'static str, rows: usize, cx: &mut App) -> Entity<Body> {
    let note = cx.new(|cx| TextInput::new("", cx).aria_label("Note"));
    cx.new(|_| Body {
        title,
        rows,
        clicks: 0,
        note,
    })
}

pub(super) struct DockDemo {
    pub(super) dock: Entity<Dock>,
    scroll: ScrollHandle,
    saved: Option<Setting<String>>,
}

impl DockDemo {
    pub fn new(log: Entity<EventLog>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let options = DockOptions {
            orientation: Orientation::Horizontal,
            auto_hide: true,
            hover_to_open: true,
            policy: OpenPolicy::Multi,
            ..DockOptions::default()
        };
        let look = DockLook {
            animated: true,
            label: "Demo dock".into(),
            ..DockLook::default()
        };
        let dock = cx.new(|cx| {
            let mut dock = Dock::new(options, look, window, cx);
            for info in &PANELS {
                add(&mut dock, panel(info, cx), cx);
            }
            let nested = nested(window, cx);
            let settings = DockPanel::new(PanelSpec::new("settings"), "Settings", nested);
            add(
                &mut dock,
                settings.look(|look| {
                    look.set_icon("⚙");
                    look.nested = true;
                }),
                cx,
            );
            dock
        });
        let saved = setting("dock.json", "");
        let settings = saved
            .as_ref()
            .and_then(|saved| serde_json::from_str(saved.get()).ok())
            .and_then(|value| DockSettings::from_saved(&value));
        if let Some(settings) = settings {
            dock.update(cx, |dock, cx| dock.restore(settings, cx));
        }
        cx.subscribe(&dock, move |this, _, event: &DockViewEvent, cx| {
            this.save(cx);
            let (name, detail) = match event {
                DockViewEvent::Changed(DockEvent::OpenChanged { id, open }) => {
                    (if *open { "open" } else { "close" }, id.clone())
                }
                DockViewEvent::Changed(DockEvent::PinChanged { id, pinned }) => {
                    (if *pinned { "pin" } else { "unpin" }, id.clone())
                }
                DockViewEvent::Changed(change) => ("dock", format!("{change:?}")),
                DockViewEvent::Detached { id } => ("detach", id.clone()),
                DockViewEvent::Redocked { id } => ("redock", id.clone()),
                DockViewEvent::DetachFailed { id, reason } => {
                    ("detach failed", format!("{id}: {reason}"))
                }
                DockViewEvent::WindowMoved { .. } => return,
            };
            log.update(cx, |log, cx| log.record(name, detail, cx));
        })
        .detach();
        Self {
            dock,
            scroll: ScrollHandle::new(),
            saved,
        }
    }

    fn save(&mut self, cx: &App) {
        let settings = self.dock.read(cx).settings();
        if let (Some(saved), Ok(json)) = (&mut self.saved, serde_json::to_string(&settings)) {
            let _ = saved.set(json);
        }
    }

    fn option(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        flip: impl Fn(&mut DockOptions, bool) + 'static,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        button(id, label, t, on)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.dock.update(cx, |dock, cx| {
                    dock.edit(|state| flip(&mut state.options, !on), cx)
                });
                cx.notify();
            }))
            .into_any_element()
    }

    fn look(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        flip: impl Fn(&mut DockLook, bool) + 'static,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        button(id, label, t, on)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.dock
                    .update(cx, |dock, cx| dock.configure(|look| flip(look, !on), cx));
                cx.notify();
            }))
            .into_any_element()
    }

    fn controls(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = theme(window, cx);
        let dock = self.dock.read(cx);
        let (options, look) = (dock.state().options.clone(), dock.look().clone());
        vec![
            self.option(
                "rail",
                "Rail",
                options.horizontal(),
                |options, on| {
                    options.orientation = if on {
                        Orientation::Horizontal
                    } else {
                        Orientation::Vertical
                    };
                },
                t,
                cx,
            ),
            self.option(
                "right-rail",
                "Rail on the right",
                options.rail_side == RailSide::Right,
                |options, on| {
                    options.rail_side = if on { RailSide::Right } else { RailSide::Left };
                },
                t,
                cx,
            ),
            self.option(
                "fill",
                "Fill",
                options.mode == DockMode::Fill,
                |options, on| {
                    options.mode = if on {
                        DockMode::Fill
                    } else {
                        DockMode::Natural
                    }
                },
                t,
                cx,
            ),
            self.option(
                "multi",
                "Several open",
                options.policy == OpenPolicy::Multi,
                |options, on| {
                    options.policy = if on {
                        OpenPolicy::Multi
                    } else {
                        OpenPolicy::Single
                    };
                },
                t,
                cx,
            ),
            self.option(
                "auto-hide",
                "Auto-hide",
                options.auto_hide,
                |options, on| options.auto_hide = on,
                t,
                cx,
            ),
            self.option(
                "hover",
                "Hover opens",
                options.hover_to_open,
                |options, on| options.hover_to_open = on,
                t,
                cx,
            ),
            self.option(
                "pan",
                "Pan the rail",
                options.rail_overflow == RailOverflow::Pan,
                |options, on| {
                    options.rail_overflow = if on {
                        RailOverflow::Pan
                    } else {
                        RailOverflow::Menu
                    };
                },
                t,
                cx,
            ),
            self.look(
                "cards",
                "Cards",
                look.appearance == Appearance::Cards,
                |look, on| {
                    look.appearance = if on {
                        Appearance::Cards
                    } else {
                        Appearance::Flush
                    };
                },
                t,
                cx,
            ),
            self.look(
                "compact",
                "Compact",
                look.density == Density::Compact,
                |look, on| {
                    look.density = if on {
                        Density::Compact
                    } else {
                        Density::Comfortable
                    };
                },
                t,
                cx,
            ),
            self.look(
                "animated",
                "Animated",
                look.animated,
                |look, on| look.animated = on,
                t,
                cx,
            ),
        ]
    }
}

fn add(dock: &mut Dock, panel: DockPanel, cx: &mut Context<Dock>) {
    dock.add_panel(panel, cx)
        .expect("demo panel ids are unique");
}

fn panel(info: &PanelInfo, cx: &mut App) -> DockPanel {
    let mut spec = PanelSpec::new(info.id);
    if info.id == "properties" {
        spec.default_size = Some(DefaultSize::Content);
    }
    DockPanel::new(spec, info.title, body(info.title, info.rows, cx)).look(
        |look: &mut PanelLook| {
            look.rail_label = Some(info.rail.into());
            look.set_icon(info.icon);
            look.detachable = true;
            look.count = Some(info.rows.to_string().into());
            match info.id {
                "problems" => look.badge = Some(Badge::Danger),
                "output" => look.badge = Some(Badge::Success),
                "watch" => look.accent = Some(rgb(0xf59e0b)),
                _ => {}
            }
        },
    )
}

/// A dock inside a panel of the outer dock.
fn nested(window: &mut Window, cx: &mut App) -> Entity<Dock> {
    cx.new(|cx| {
        let look = DockLook {
            label: "Settings groups".into(),
            ..DockLook::default()
        };
        let mut dock = Dock::new(DockOptions::default(), look, window, cx);
        for title in NESTED_PANELS {
            let content = body(title, 3, cx);
            add(
                &mut dock,
                DockPanel::new(PanelSpec::new(title), title, content),
                cx,
            );
        }
        dock
    })
}

impl Render for DockDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let expand =
            button("expand-all", "Open all", t, false).on_click(cx.listener(|this, _, _, cx| {
                this.dock.update(cx, |dock, cx| {
                    dock.edit(
                        |state| {
                            // Unpinned panels would otherwise float in one pile.
                            state.options.auto_hide = false;
                            state.expand_all();
                        },
                        cx,
                    )
                });
            }));
        let collapse = button("collapse-all", "Close all", t, false).on_click(cx.listener(
            |this, _, _, cx| {
                this.dock
                    .update(cx, |dock, cx| dock.edit(|state| state.collapse_all(), cx));
            },
        ));
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(self.controls(window, cx))
                    .child(expand)
                    .child(collapse),
            )
            .child(div().text_xs().text_color(t.muted).child(
                "Hover or click a button to float its panel. Pin it to dock a column, then drag \
                 edges and titles, or open it in its own window. Right-click for more.",
            ))
            .child(
                div()
                    .id("dock-frame")
                    .h(px(DOCK_PX))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(self.dock.clone())
                    .follow_focus(&self.scroll),
            )
    }
}
