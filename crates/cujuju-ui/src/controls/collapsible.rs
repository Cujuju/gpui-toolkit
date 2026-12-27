//! A titled section that opens and closes.

use super::presence::closing_content;
use super::support::{DISCLOSURE, Motion, On, TextDirection, focus_ring, icon, row, transition};
use crate::{hooks::FocusScrollExt, theme::theme};
use cujuju_core::collapsible::{CollapsibleChange, CollapsibleState};
use gpui::{
    AnyElement, App, ElementId, Entity, FocusHandle, FontWeight, Pixels, Role, SharedString,
    Transformation, WeakFocusHandle, Window, div, percentage, prelude::*, px, rgb,
};
use std::rc::Rc;

const CLOSED_ARROW: u32 = 0xf59e0b;
const ARROW_SIZE: f32 = 10.;
const TITLE_SIZE: f32 = 14.;
const COUNT_SIZE: f32 = 10.;
const PANEL_RADIUS: f32 = 4.;
const HEADER_GAP: f32 = 6.;
const HEADER_TOP: f32 = 4.;
const HEADER_BOTTOM: f32 = 12.;
const PANEL_PADDING_X: f32 = 12.;
const PANEL_PADDING_Y: f32 = 8.;
const SECTION_GAP: f32 = 16.;
const QUARTER_TURN: f32 = 0.25;
const MOTION: Motion = Motion::ease(180);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CollapsibleVariant {
    #[default]
    Section,
    /// A bordered surface.
    Panel,
}

type BuildContent = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
pub struct Collapsible {
    id: ElementId,
    title: SharedString,
    title_content: Option<AnyElement>,
    content: BuildContent,
    state: Option<Entity<CollapsibleState>>,
    default_open: bool,
    force_open: Option<bool>,
    on_change: Option<On<bool>>,
    on_persist: Option<On<bool>>,
    count: Option<usize>,
    actions: Option<AnyElement>,
    icons: Option<(AnyElement, AnyElement)>,
    icon: Option<AnyElement>,
    uppercase: bool,
    variant: CollapsibleVariant,
    lazy_mount: bool,
    keep_mounted: bool,
    animated: bool,
    accessible_label: Option<SharedString>,
}

/// `content` runs only when the content is rendered.
pub fn collapsible<E: IntoElement>(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    content: impl FnOnce(&mut Window, &mut App) -> E + 'static,
) -> Collapsible {
    Collapsible {
        id: id.into(),
        title: title.into(),
        title_content: None,
        content: Box::new(move |window, cx| content(window, cx).into_any_element()),
        state: None,
        default_open: true,
        force_open: None,
        on_change: None,
        on_persist: None,
        count: None,
        actions: None,
        icons: None,
        icon: None,
        uppercase: false,
        variant: CollapsibleVariant::default(),
        lazy_mount: false,
        keep_mounted: true,
        animated: false,
        accessible_label: None,
    }
}

impl Collapsible {
    /// Uses state held by the owner, which can then toggle or reset the section itself.
    #[must_use]
    pub fn state(mut self, state: Entity<CollapsibleState>) -> Self {
        self.state = Some(state);
        self
    }

    /// The state on first render. Pass a saved value here to restore it.
    #[must_use]
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// Overrides the state until the user toggles it or this value changes.
    #[must_use]
    pub fn force_open(mut self, force: Option<bool>) -> Self {
        self.force_open = force;
        self
    }

    #[must_use]
    pub fn on_change(mut self, listener: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(listener));
        self
    }

    /// Receives each value worth saving.
    #[must_use]
    pub fn on_persist(mut self, listener: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_persist = Some(Rc::new(listener));
        self
    }

    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// Controls at the trailing edge of the header. They do not toggle the section.
    #[must_use]
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }

    /// Shows this in place of the title. The title still names the section.
    #[must_use]
    pub fn title_content(mut self, content: impl IntoElement) -> Self {
        self.title_content = Some(content.into_any_element());
        self
    }

    /// One icon for both states.
    #[must_use]
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// Separate icons for open and closed.
    #[must_use]
    pub fn icons(mut self, open: impl IntoElement, closed: impl IntoElement) -> Self {
        self.icons = Some((open.into_any_element(), closed.into_any_element()));
        self
    }

    #[must_use]
    pub fn uppercase(mut self) -> Self {
        self.uppercase = true;
        self
    }

    #[must_use]
    pub fn variant(mut self, variant: CollapsibleVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Skips the content until the section first opens.
    #[must_use]
    pub fn lazy_mount(mut self) -> Self {
        self.lazy_mount = true;
        self
    }

    /// Whether closed content keeps its element state. On by default.
    #[must_use]
    pub fn keep_mounted(mut self, keep: bool) -> Self {
        self.keep_mounted = keep;
        self
    }

    #[must_use]
    pub fn animated(mut self) -> Self {
        self.animated = true;
        self
    }

    /// Names the whole section as a group.
    #[must_use]
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }
}

struct Mounted {
    ever_open: bool,
    /// At the last render.
    open: bool,
    height: Option<Pixels>,
    header: FocusHandle,
    region: FocusHandle,
    /// What had focus at the last render.
    focused: Option<WeakFocusHandle>,
}

/// Moves focus out of closed content. Focus that came in from `before` goes on in the same direction,
/// since GPUI cannot take a whole region out of the tab order. Any other goes to the header.
fn leave_region(
    header: &FocusHandle,
    region: &FocusHandle,
    focused: Option<&FocusHandle>,
    before: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    let inside = region.contains_focused(window, cx);
    let now = window.focused(cx);
    if !inside && now.is_some() && now.as_ref() != focused {
        return;
    }
    // Hidden content is in no frame, so its focus has nowhere to go on from.
    let before = before.filter(|before| inside && !region.contains(before, window));
    let Some(before) = before else {
        window.focus(header, cx);
        return;
    };
    window.focus(&before, cx);
    window.focus_next(cx);
    let step = if region.contains_focused(window, cx) {
        Window::focus_next
    } else {
        window.focus(&before, cx);
        window.focus_prev(cx);
        Window::focus_prev
    };
    while region.contains_focused(window, cx) {
        step(window, cx);
    }
}

impl RenderOnce for Collapsible {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let key = |part: &'static str| ElementId::from((self.id.clone(), part));
        let (default_open, force_open) = (self.default_open, self.force_open);
        let state = self.state.unwrap_or_else(|| {
            window.use_keyed_state(key("state"), cx, |_, _| {
                CollapsibleState::new(default_open, force_open)
            })
        });
        let (on_change, on_persist) = (self.on_change, self.on_persist);
        let report = move |change: CollapsibleChange, window: &mut Window, cx: &mut App| {
            if let (Some(open), Some(listener)) = (change.persist, &on_persist) {
                listener(open, window, cx);
            }
            if let (Some(open), Some(listener)) = (change.open, &on_change) {
                listener(open, window, cx);
            }
        };
        let forced = state.update(cx, |state, _| state.set_forced(force_open));
        if forced != CollapsibleChange::default() {
            // On<bool>s may change the view that is being rendered.
            let report = report.clone();
            window.defer(cx, move |window, cx| report(forced, window, cx));
        }

        let open = state.read(cx).is_open();
        let target = if open { 1. } else { 0. };
        let turn = transition(key("turn"), target, MOTION, window, cx);
        let shown = if self.animated {
            turn.clamp(0., 1.)
        } else {
            target
        };
        let mounted = window.use_keyed_state(key("content"), cx, |_, cx| Mounted {
            ever_open: false,
            open,
            height: None,
            header: cx.focus_handle().tab_stop(true),
            region: cx.focus_handle(),
            focused: None,
        });
        let was_open = mounted.update(cx, |mounted, _| std::mem::replace(&mut mounted.open, open));
        let (ever_open, height, header_focus, region_focus) = mounted.update(cx, |mounted, _| {
            mounted.ever_open |= open;
            let (header, region) = (mounted.header.clone(), mounted.region.clone());
            (mounted.ever_open, mounted.height, header, region)
        });
        // Closing content no longer takes input, even while it is still moving out of view.
        if !open && region_focus.contains_focused(window, cx) {
            let (header, region) = (header_focus.clone(), region_focus.clone());
            // Focus was in the content as it closed, or has just come in.
            let before = mounted.read(cx).focused.as_ref().filter(|_| !was_open);
            let before = before.and_then(|before| before.upgrade());
            let focused = window.focused(cx).map(|focus| focus.downgrade());
            window.defer(cx, move |window, cx| {
                let focused = focused.and_then(|focus| focus.upgrade());
                leave_region(&header, &region, focused.as_ref(), before, window, cx);
            });
        } else {
            let focused = window.focused(cx).map(|focus| focus.downgrade());
            mounted.update(cx, |mounted, _| mounted.focused = focused);
        }
        let visible = shown > 0. || open;
        let render_content = visible || (self.keep_mounted && (!self.lazy_mount || ever_open));

        let panel = self.variant == CollapsibleVariant::Panel;
        let content = render_content
            .then(|| (self.content)(window, cx))
            .map(|content| {
                let moving = visible && shown < 1.;
                div()
                    .relative()
                    .overflow_hidden()
                    .when(!visible, |clip| clip.hidden())
                    .when(moving, |clip| clip.h(height.unwrap_or_default() * shown))
                    .on_children_prepainted(move |bounds, _, cx| {
                        let height = bounds.first().map(|bounds| bounds.size.height);
                        mounted.update(cx, |mounted, _| mounted.height = height);
                    })
                    .child(closing_content(
                        div()
                            .id(key("region"))
                            .track_focus(&region_focus)
                            .role(Role::Region)
                            .aria_label(self.title.clone())
                            .flex_none()
                            .when(panel, |content| {
                                content.px(px(PANEL_PADDING_X)).py(px(PANEL_PADDING_Y))
                            })
                            .child(content),
                        !open,
                    ))
                    .when(!open, |clip| {
                        // Last in the tab order, so Tab goes from the header to what follows.
                        clip.tab_group().tab_index(isize::MAX).tab_stop(false)
                    })
            });

        let arrow_color = if open {
            palette.muted
        } else {
            rgb(CLOSED_ARROW)
        };
        let arrow = match (self.icons, self.icon) {
            (Some((open_icon, closed_icon)), _) => {
                if open {
                    open_icon
                } else {
                    closed_icon
                }
            }
            (None, Some(icon)) => icon,
            (None, None) => {
                let turn = turn * QUARTER_TURN
                    + if rtl {
                        (1. - turn) * 2. * QUARTER_TURN
                    } else {
                        0.
                    };
                icon(DISCLOSURE, ARROW_SIZE)
                    .text_color(arrow_color)
                    .with_transformation(Transformation::rotate(percentage(turn)))
                    .into_any_element()
            }
        };
        let title: SharedString = if self.uppercase {
            self.title.to_uppercase().into()
        } else {
            self.title.clone()
        };
        let header = row(rtl)
            .id(key("header"))
            .debug_selector(|| format!("{}-header", self.title))
            .track_focus(&header_focus)
            .reveal_on_focus()
            .role(Role::Button)
            .aria_label(match self.count {
                Some(count) => format!("{} ({count})", self.title).into(),
                None => self.title.clone(),
            })
            .aria_expanded(open)
            .flex_none()
            .items_center()
            .gap(px(HEADER_GAP))
            .cursor_pointer()
            .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
            .child(
                div()
                    .text_color(arrow_color)
                    .text_size(px(ARROW_SIZE))
                    .child(arrow),
            )
            .child(
                div()
                    .text_size(px(TITLE_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.muted)
                    .child(
                        self.title_content
                            .unwrap_or_else(|| title.into_any_element()),
                    ),
            )
            .when_some(self.count, |header, count| {
                header.child(
                    div()
                        .text_size(px(COUNT_SIZE))
                        .text_color(palette.muted)
                        .child(format!("({count})")),
                )
            })
            .on_click(move |_, window, cx| {
                let change = state.update(cx, |state, cx| {
                    cx.notify();
                    state.toggle()
                });
                report(change, window, cx);
            });

        div()
            .id(self.id.clone())
            .when_some(self.accessible_label, |root, label| {
                root.role(Role::Group).aria_label(label)
            })
            .flex()
            .flex_col()
            .mb(px(SECTION_GAP))
            .when(panel, |root| {
                root.overflow_hidden()
                    .rounded(px(PANEL_RADIUS))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.surface)
            })
            .child(
                row(rtl)
                    .items_center()
                    .map(|header| {
                        if panel {
                            header.px(px(PANEL_PADDING_X)).py(px(PANEL_PADDING_Y))
                        } else {
                            header.mt(px(HEADER_TOP)).mb(px(HEADER_BOTTOM))
                        }
                    })
                    .child(header)
                    .when_some(self.actions, |header, actions| {
                        header.child(div().flex_1()).child(
                            row(rtl)
                                .flex_none()
                                .items_center()
                                .gap(px(HEADER_GAP))
                                .child(actions),
                        )
                    }),
            )
            .children(content)
    }
}
