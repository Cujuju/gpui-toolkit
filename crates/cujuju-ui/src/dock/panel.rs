//! What a host gives the dock for each panel.
use crate::theme::Theme;
use cujuju_workspace::dock::PanelSpec;
use gpui::{AnyElement, AnyView, App, IntoElement, Rgba, ScrollHandle, SharedString, Window, rgb};
use std::rc::Rc;

const WARNING: u32 = 0xf59e0b;

/// Host-drawn content inside a header, such as an icon or a row of buttons.
pub type PanelSlot = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type BuildContent = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

/// Whether a panel needs attention. A count says how much; this says how urgent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Info,
    Success,
    Warning,
    Danger,
}

impl Badge {
    pub(super) fn color(self, theme: Theme, accent: Rgba) -> Rgba {
        match self {
            Self::Info => accent,
            Self::Success => theme.green,
            Self::Warning => rgb(WARNING),
            Self::Danger => theme.red,
        }
    }
}

/// How a panel is titled and marked. Change it at any time with [`super::Dock::update_panel`].
#[derive(Clone, Default)]
pub struct PanelLook {
    pub title: SharedString,
    /// Replaces the title on the rail.
    pub rail_label: Option<SharedString>,
    pub tooltip: Option<SharedString>,
    pub icon: Option<PanelSlot>,
    pub count: Option<SharedString>,
    pub badge: Option<Badge>,
    pub accent: Option<Rgba>,
    /// Buttons at the end of the title bar.
    pub actions: Option<PanelSlot>,
    /// Offers to open the panel in its own window.
    pub detachable: bool,
    /// The content is another dock: indented, without padding of its own.
    pub nested: bool,
}

#[derive(Clone)]
enum Content {
    View(AnyView),
    Lazy(BuildContent),
}

pub struct DockPanel {
    pub spec: PanelSpec,
    pub look: PanelLook,
    content: Content,
}

impl DockPanel {
    /// `content` stays alive while the panel is closed.
    pub fn new(
        spec: PanelSpec,
        title: impl Into<SharedString>,
        content: impl Into<AnyView>,
    ) -> Self {
        Self::with_content(spec, title.into(), Content::View(content.into()))
    }

    /// Builds the content when the panel first opens, then keeps it. A leaf builds it on every
    /// opening, since a closed leaf keeps nothing.
    pub fn lazy(
        spec: PanelSpec,
        title: impl Into<SharedString>,
        build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        Self::with_content(spec, title.into(), Content::Lazy(Rc::new(build)))
    }

    fn with_content(spec: PanelSpec, title: SharedString, content: Content) -> Self {
        Self {
            spec,
            look: PanelLook {
                title,
                ..PanelLook::default()
            },
            content,
        }
    }

    pub fn look(mut self, change: impl FnOnce(&mut PanelLook)) -> Self {
        change(&mut self.look);
        self
    }
}

impl PanelLook {
    pub fn set_icon(&mut self, icon: impl Into<SharedString>) {
        let icon = icon.into();
        self.icon = Some(Rc::new(move |_, _| icon.clone().into_any_element()));
    }

    pub(super) fn label_on_rail(&self) -> SharedString {
        self.rail_label
            .clone()
            .unwrap_or_else(|| self.title.clone())
    }
}

/// A registered panel. The view and scroll position outlive every move.
pub(super) struct PanelEntry {
    pub look: PanelLook,
    pub scroll: ScrollHandle,
    source: Content,
    view: Option<AnyView>,
}

impl PanelEntry {
    pub fn new(panel: DockPanel) -> (PanelSpec, Self) {
        let source = panel.content;
        let view = match &source {
            Content::View(view) => Some(view.clone()),
            Content::Lazy(_) => None,
        };
        let entry = Self {
            look: panel.look,
            scroll: ScrollHandle::new(),
            source,
            view,
        };
        (panel.spec, entry)
    }

    pub fn view(&self) -> Option<AnyView> {
        self.view.clone()
    }

    pub fn needs_view(&self) -> Option<BuildContent> {
        match (&self.view, &self.source) {
            (None, Content::Lazy(build)) => Some(build.clone()),
            _ => None,
        }
    }

    pub fn set_view(&mut self, view: AnyView) {
        self.view = Some(view);
    }

    /// Lets go of a closed leaf's content, unless the host holds it.
    pub fn release(&mut self) {
        if matches!(self.source, Content::Lazy(_)) {
            self.view = None;
        }
    }
}
