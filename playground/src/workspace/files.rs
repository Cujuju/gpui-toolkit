use crate::log::EventLog;
use cujuju_ui::dock::{Dock, DockBreadcrumbs, DockLook, DockPanel, DockViewEvent};
use cujuju_ui::{hooks::FocusScrollExt, theme::theme};
use cujuju_workspace::dock::{
    DefaultSize, DockEvent, DockOptions, LeafSpec, OpenPolicy, Orientation, PanelSpec,
};
use gpui::{
    App, Context, Entity, IntoElement, SharedString, WeakEntity, Window, div, prelude::*, px, rgb,
};

const COLUMNS_PX: f32 = 330.;
const FILES_ACCENT: u32 = 0xf59e0b;
const DETAIL_ACCENT: u32 = 0x10b981;
const SYMBOL_ACCENT: u32 = 0xa78bfa;
const DETAIL_WIDTH: f64 = 260.;
const SYMBOL_WIDTH: f64 = 220.;

const FOLDERS: [(&str, &[&str]); 3] = [
    ("components", &["shell.rs", "panel.rs", "rail.rs"]),
    ("hooks", &["drag.rs", "escape.rs"]),
    ("utils", &["format.rs", "clamp.rs", "dates.rs"]),
];
/// Only some files have symbols, so the chain also shows where it ends.
const SYMBOLS: [(&str, &[&str]); 3] = [
    ("shell.rs", &["Shell", "shell_layout"]),
    ("panel.rs", &["Panel", "PanelHeader"]),
    ("format.rs", &["price", "quantity"]),
];

/// One step along the path. Each opens the next column.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Folder,
    File,
    Symbol,
}

/// Rows of one column, drawn from the demo's selection.
struct PickList {
    demo: WeakEntity<FilesDemo>,
    step: Step,
}

impl Render for PickList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let step = self.step;
        let (rows, chosen) = self
            .demo
            .read_with(cx, |demo, _| (demo.rows(step), demo.chosen(step)))
            .unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .text_xs()
            .children(rows.into_iter().map(|row| {
                let demo = self.demo.clone();
                div()
                    .id(row)
                    .debug_selector(move || format!("pick-{row}"))
                    .focusable()
                    .tab_stop(true)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(chosen == Some(row), |item| {
                        item.bg(t.surface_2).text_color(t.accent)
                    })
                    .hover(move |style| style.bg(t.surface_2))
                    .focus_visible(|style| style.underline())
                    .child(row)
                    .on_click(move |_, _, cx| {
                        demo.update(cx, |demo, cx| demo.pick(step, Some(row), cx))
                            .ok();
                    })
                    .reveal_on_focus()
            }))
    }
}

struct Note(WeakEntity<FilesDemo>);

impl Render for Note {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let names = self.0.read_with(cx, |demo, _| (demo.symbol, demo.file));
        let (symbol, file) = names.unwrap_or_default();
        div().text_xs().flex().flex_col().gap_1().children([
            symbol.unwrap_or_default().to_owned(),
            format!("Declared in {}", file.unwrap_or_default()),
            "3 references".to_owned(),
        ])
    }
}

pub(super) struct FilesDemo {
    dock: Entity<Dock>,
    crumbs: Entity<DockBreadcrumbs>,
    custom: Entity<DockBreadcrumbs>,
    folder: Option<&'static str>,
    file: Option<&'static str>,
    symbol: Option<&'static str>,
}

impl FilesDemo {
    pub fn new(log: Entity<EventLog>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let options = DockOptions {
            orientation: Orientation::Horizontal,
            policy: OpenPolicy::Multi,
            reorderable: false,
            ..DockOptions::default()
        };
        let demo = cx.weak_entity();
        let look = DockLook {
            label: "File columns".into(),
            ..DockLook::default()
        };
        let dock = cx.new(|cx| {
            let mut dock = Dock::new(options, look, window, cx);
            let list = |step, cx: &mut App| {
                let demo = demo.clone();
                cx.new(|_| PickList { demo, step })
            };
            let root = PanelSpec {
                default_open: true,
                ..PanelSpec::new("src")
            };
            let detail = PanelSpec {
                default_size: Some(DefaultSize::Px(DETAIL_WIDTH)),
                ..PanelSpec::leaf(
                    "detail",
                    LeafSpec {
                        parent: Some("files".into()),
                        open: false,
                    },
                )
            };
            let symbol = PanelSpec {
                default_size: Some(DefaultSize::Px(SYMBOL_WIDTH)),
                ..PanelSpec::leaf(
                    "symbol",
                    LeafSpec {
                        parent: Some("detail".into()),
                        open: false,
                    },
                )
            };
            let accented =
                |panel: DockPanel, accent: u32| panel.look(|look| look.accent = Some(rgb(accent)));
            let note = cx.new(|_| Note(demo.clone()));
            let panels = [
                DockPanel::new(root, "src", list(Step::Folder, cx)),
                accented(
                    DockPanel::new(PanelSpec::new("files"), "files", list(Step::File, cx)),
                    FILES_ACCENT,
                ),
                accented(
                    DockPanel::new(detail, "", list(Step::Symbol, cx)),
                    DETAIL_ACCENT,
                ),
                accented(DockPanel::new(symbol, "", note), SYMBOL_ACCENT),
            ];
            for panel in panels {
                dock.add_panel(panel, cx)
                    .expect("demo panel ids are unique");
            }
            dock
        });
        cx.subscribe(&dock, move |this, _, event: &DockViewEvent, cx| {
            let DockViewEvent::Changed(event) = event else {
                return;
            };
            match event {
                DockEvent::LeafCloseRequested { id } if id == "detail" => {
                    this.pick(Step::File, None, cx);
                }
                DockEvent::LeafCloseRequested { .. } => this.pick(Step::Symbol, None, cx),
                DockEvent::OpenChanged { id, open: false } if id == "files" => {
                    this.pick(Step::Folder, None, cx);
                }
                _ => {}
            }
            log.update(cx, |log, cx| {
                log.record("columns", format!("{event:?}"), cx)
            });
        })
        .detach();
        let crumbs = cx.new(|cx| DockBreadcrumbs::new(dock.clone(), cx));
        let custom = cx.new(|cx| {
            DockBreadcrumbs::new(dock.clone(), cx)
                .separator("/")
                .render_crumb(|id, _, _| {
                    div()
                        .child(SharedString::from(id.to_uppercase()))
                        .into_any_element()
                })
        });
        Self {
            dock,
            crumbs,
            custom,
            folder: None,
            file: None,
            symbol: None,
        }
    }

    fn rows(&self, step: Step) -> Vec<&'static str> {
        let under = |table: &[(&str, &'static [&'static str])], name: Option<&str>| {
            let row = table.iter().find(|(key, _)| Some(*key) == name);
            row.map(|(_, rows)| rows.to_vec()).unwrap_or_default()
        };
        match step {
            Step::Folder => FOLDERS.map(|(name, _)| name).to_vec(),
            Step::File => under(&FOLDERS, self.folder),
            Step::Symbol => under(&SYMBOLS, self.file),
        }
    }

    fn chosen(&self, step: Step) -> Option<&'static str> {
        match step {
            Step::Folder => self.folder,
            Step::File => self.file,
            Step::Symbol => self.symbol,
        }
    }

    /// Records a choice, forgets what hung from the old one, and opens or closes the columns.
    fn pick(&mut self, step: Step, row: Option<&'static str>, cx: &mut Context<Self>) {
        if self.chosen(step) == row {
            return;
        }
        if step == Step::Folder {
            self.folder = row;
        }
        if step != Step::Symbol {
            self.file = row.filter(|_| step == Step::File);
        }
        self.symbol = row.filter(|_| step == Step::Symbol);
        let (folder, file, symbol) = (self.folder, self.file, self.symbol);
        let files = self.rows(Step::File).len();
        // Events from this change come back here, so the dock is edited after the choice is kept.
        self.dock.update(cx, |dock, cx| {
            dock.update_panel(
                "files",
                |look| {
                    look.title = folder.unwrap_or("files").into();
                    look.count = Some(files.to_string().into());
                },
                cx,
            );
            dock.update_panel(
                "detail",
                |look| look.title = file.unwrap_or_default().into(),
                cx,
            );
            dock.update_panel(
                "symbol",
                |look| look.title = symbol.unwrap_or_default().into(),
                cx,
            );
            dock.edit(
                |state| {
                    state.set_open("files", folder.is_some());
                    state.set_leaf("detail", file.is_some());
                    state.set_leaf("symbol", symbol.is_some());
                },
                cx,
            );
        });
        cx.notify();
    }
}

impl Render for FilesDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_3()
            .child(div().text_xs().text_color(t.muted).child(
                "Pick a folder, a file, then a symbol. A step in the path closes the columns \
                 after it, and closing a file also closes its symbol.",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(self.crumbs.clone())
                    .child(div().h(px(COLUMNS_PX)).child(self.dock.clone())),
            )
            .child(self.custom.clone())
    }
}
