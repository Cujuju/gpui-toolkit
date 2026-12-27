//! Covers the workspace while a new tile waits for a spot.
use super::options::TilingEvent;
use super::workspace::TilingWorkspace;
use super::{length, number};
use crate::gestures::GestureOwner;
use crate::theme::theme;
use cujuju_workspace::tiling::{
    DockSide, DropZone, InsertionPlan, LayoutRect, TileLayout, TileNode, insert_tile,
    plan_placement, plan_placement_at,
};
use gpui::{
    App, Context, Div, Entity, FocusHandle, FontWeight, HoverListenerMode, KeyDownEvent,
    MouseButton, Pixels, Point, Role, SharedString, Stateful, Window, div, prelude::*, px,
};
use std::collections::HashMap;

/// The side a focused tile starts on before an arrow key picks one.
const DEFAULT_ZONE: DropZone = DropZone::Side(DockSide::Right);
/// With tab groups on, this key picks the center: add as a tab.
const TAB_KEY: &str = "t";
const PREVIEW_TINT: f32 = 0.18;
const CAPTION_INSET: Pixels = px(16.);
const CAPTION_TEXT: Pixels = px(12.);

#[derive(Clone)]
struct Choice {
    target_id: String,
    zone: DropZone,
    plan: InsertionPlan,
}

pub(super) struct Placing {
    pub id: String,
    label: SharedString,
    choice: Option<Choice>,
    /// The tile whose keyboard target last had focus.
    focused: Option<String>,
    targets: HashMap<String, FocusHandle>,
    cancel: FocusHandle,
    opener: Option<FocusHandle>,
}

fn side_name(side: DockSide) -> &'static str {
    match side {
        DockSide::Left => "left",
        DockSide::Right => "right",
        DockSide::Top => "top",
        DockSide::Bottom => "bottom",
    }
}

fn place(element: Div, rect: LayoutRect) -> Div {
    element
        .absolute()
        .left(length(rect.x))
        .top(length(rect.y))
        .w(length(rect.width))
        .h(length(rect.height))
}

impl TilingWorkspace {
    /// Asks the user where a new tile goes. An empty workspace places it at once.
    pub fn start_placing(
        &mut self,
        id: impl Into<String>,
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = id.into();
        self.end_gesture(crate::hooks::DragReason::Dispose, window, cx);
        self.cancel_placing(window, cx);
        let Some(root) = &self.layout else {
            self.layout = Some(TileNode::tile(id.clone()));
            cx.emit(TilingEvent::LayoutChanged);
            cx.emit(TilingEvent::Placed { id });
            cx.notify();
            return;
        };
        if root.find_slot(&id).is_some() {
            return;
        }
        let cancel = cx.focus_handle();
        self.placing = Some(Placing {
            id,
            label: label.into(),
            choice: None,
            focused: None,
            targets: HashMap::new(),
            opener: window.focused(cx),
            cancel: cancel.clone(),
        });
        window.focus(&cancel, cx);
        self.escape.open(None, false);
        self.sync_overlay(cx);
    }

    pub fn cancel_placing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.close_placing(window, cx) {
            cx.emit(TilingEvent::PlacingCancelled { id });
        }
    }

    pub fn is_placing(&self) -> bool {
        self.placing.is_some()
    }

    fn close_placing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<String> {
        let placing = self.placing.take()?;
        self.escape.close();
        if let Some(opener) = placing.opener {
            window.focus(&opener, cx);
        }
        self.sync_overlay(cx);
        Some(placing.id)
    }

    fn zones(&self) -> &'static [DropZone] {
        if self.options.tabs {
            &DropZone::ALL
        } else {
            &DropZone::SIDES
        }
    }

    fn choice_at(&self, position: Point<Pixels>) -> Option<Choice> {
        let (root, placing) = (self.layout.as_ref()?, self.placing.as_ref()?);
        let geometry = self.geometry();
        let local = self.local(position);
        let (_, space) = geometry.placement_start(root, "");
        let shown = cujuju_workspace::tiling::PlanSpace {
            size: geometry.size,
            ..space
        };
        let target = plan_placement_at(
            root,
            &placing.id,
            shown,
            &geometry.options,
            (number(local.x), number(local.y)),
            self.zones(),
            self.options.placement,
            |target| {
                let (root, space) = geometry.placement_start(root, target);
                (root, space.size)
            },
        )?;
        Some(Choice {
            target_id: target.hit.target_id,
            zone: target.hit.zone,
            plan: target.plan,
        })
    }

    fn choice_for(&self, target_id: &str, zone: DropZone) -> Option<Choice> {
        let (root, placing) = (self.layout.as_ref()?, self.placing.as_ref()?);
        let geometry = self.geometry();
        let (start, space) = geometry.placement_start(root, target_id);
        Some(Choice {
            target_id: target_id.to_owned(),
            zone,
            plan: plan_placement(
                &start,
                &placing.id,
                target_id,
                zone,
                self.options.placement,
                space,
                &geometry.options,
            ),
        })
    }

    fn choose(&mut self, choice: Option<Choice>, cx: &mut Context<Self>) {
        if let Some(placing) = &mut self.placing {
            placing.choice = choice;
            cx.notify();
        }
    }

    fn commit_choice(
        &mut self,
        choice: Option<Choice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choose(choice.clone(), cx);
        let (Some(choice), Some(root), Some(placing)) = (choice, &self.layout, &self.placing)
        else {
            return;
        };
        let InsertionPlan::Valid { shares, .. } = choice.plan else {
            return;
        };
        let geometry = self.geometry();
        let target = choice.target_id.as_str();
        let (start, _) = geometry.placement_start(root, target);
        let next = insert_tile(&start, &placing.id, target, choice.zone, shares);
        let edit = geometry.finish(Some(root), Some(next), Some(target));
        let id = placing.id.clone();
        self.apply(edit, cx);
        self.close_placing(window, cx);
        cx.emit(TilingEvent::Placed { id });
    }

    fn placement_key(
        &mut self,
        target_id: &str,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let zone = match event.keystroke.key.as_str() {
            "left" => DropZone::Side(DockSide::Left),
            "right" => DropZone::Side(DockSide::Right),
            "up" => DropZone::Side(DockSide::Top),
            "down" => DropZone::Side(DockSide::Bottom),
            TAB_KEY if self.options.tabs => DropZone::Center,
            "enter" | "space" => {
                let picked = self
                    .placing
                    .as_ref()
                    .and_then(|placing| placing.choice.as_ref())
                    .filter(|choice| choice.target_id == target_id)
                    .map_or(DEFAULT_ZONE, |choice| choice.zone);
                let choice = self.choice_for(target_id, picked);
                cx.stop_propagation();
                self.commit_choice(choice, window, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        let choice = self.choice_for(target_id, zone);
        self.choose(choice, cx);
    }

    /// Previews the focused tile's side as soon as focus lands on it.
    fn follow_focus(&mut self, layout: &TileLayout, window: &Window, cx: &mut Context<Self>) {
        let Some(placing) = &mut self.placing else {
            return;
        };
        let mut focused = None;
        for slot in &layout.slots {
            let handle = placing
                .targets
                .entry(slot.slot.key().to_owned())
                .or_insert_with(|| cx.focus_handle().tab_stop(true));
            if handle.is_focused(window) {
                focused = Some(slot.slot.key().to_owned());
            }
        }
        if placing.focused == focused {
            return;
        }
        placing.focused.clone_from(&focused);
        let zone = placing.choice.as_ref().map_or(DEFAULT_ZONE, |c| c.zone);
        if let Some(id) = focused {
            let choice = self.choice_for(&id, zone);
            self.choose(choice, cx);
        }
    }

    fn caption(&self, choice: Option<&Choice>) -> String {
        let keyboard = self.options.keyboard_placement;
        let Some(choice) = choice else {
            return if keyboard {
                "Point at a tile and click a side, or Tab to a tile and press an arrow key".into()
            } else {
                "Point at a tile, then click the side to place it on".into()
            };
        };
        if let Some(reason) = choice.plan.reason() {
            return reason.to_string();
        }
        let verb = if keyboard {
            "Click or press Enter"
        } else {
            "Click"
        };
        match choice.zone {
            DropZone::Center => format!("{verb} to add as a tab"),
            DropZone::Side(side) => format!("{verb} to place on the {}", side_name(side)),
        }
    }
}

pub(super) fn placement_layer(
    workspace: &Entity<TilingWorkspace>,
    layout: &TileLayout,
    window: &mut Window,
    cx: &mut App,
) -> Option<Stateful<Div>> {
    workspace.update(cx, |this, cx| {
        if this.options.keyboard_placement {
            this.follow_focus(layout, window, cx);
        }
    });
    let this = workspace.read(cx);
    let placing = this.placing.as_ref()?;
    let theme = theme(window, cx);
    let choice = placing.choice.clone();
    let title = format!("Place {}", placing.label);
    let caption = this.caption(choice.as_ref());
    let cancel = placing.cancel.clone().tab_stop(true);
    let targets = layout
        .slots
        .iter()
        .filter(|_| this.options.keyboard_placement)
        .filter_map(|slot| {
            let id = slot.slot.key().to_owned();
            let focus = placing.targets.get(&id)?;
            let label = (this.options.tile_label)(&id);
            let workspace = workspace.clone();
            let target = place(div(), slot.rect)
                .id(SharedString::from(format!("place-{id}")))
                .role(Role::Button)
                .aria_label(format!("Place beside {label}"))
                .track_focus(focus)
                .rounded_lg()
                .focus_visible(|style| style.border_2().border_color(theme.accent))
                .on_key_down(move |event, window, cx| {
                    workspace.update(cx, |this, cx| {
                        this.placement_key(&id, event, window, cx);
                    });
                });
            Some(target)
        })
        .collect::<Vec<_>>();
    let preview = choice.map(|choice| {
        let valid = choice.plan.is_valid();
        let color = if valid { theme.accent } else { theme.red };
        let target = match choice.plan {
            InsertionPlan::Valid { target_rect, .. } => Some(
                place(div(), target_rect)
                    .rounded_lg()
                    .border_1()
                    .border_dashed()
                    .border_color(theme.muted),
            ),
            InsertionPlan::Blocked { .. } => None,
        };
        let preview = place(div(), choice.plan.rect())
            .debug_selector(move || format!("placement-preview-{valid}"))
            .rounded_lg()
            .border_1()
            .border_color(color)
            .bg(color.opacity(PREVIEW_TINT));
        div().absolute().size_full().children(target).child(preview)
    });
    let (moved, left, clicked, right, closed) = (
        workspace.clone(),
        workspace.clone(),
        workspace.clone(),
        workspace.clone(),
        workspace.clone(),
    );
    let caption = div()
        .id("placement-caption")
        .role(Role::Status)
        .occlude()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .shadow_lg()
        .cursor_default()
        .text_color(theme.text)
        .text_size(CAPTION_TEXT)
        .child(
            div()
                .min_w_0()
                .child(div().font_weight(FontWeight::BOLD).child(title.clone()))
                .child(div().text_color(theme.muted).child(caption)),
        )
        .child(
            div()
                .id("cancel-placing")
                .debug_selector(|| "cancel-placing".into())
                .role(Role::Button)
                .aria_label("Cancel")
                .track_focus(&cancel)
                .flex_none()
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .text_color(theme.muted)
                .cursor_pointer()
                .hover(|style| style.text_color(theme.text))
                .focus_visible(|style| style.border_color(theme.accent))
                .child("Cancel  Esc")
                .on_click(move |_, window, cx| {
                    closed.update(cx, |this, cx| this.cancel_placing(window, cx));
                }),
        );
    Some(
        div()
            .id("placement")
            .role(Role::Dialog)
            .aria_label(title)
            .absolute()
            .size_full()
            .occlude()
            .cursor_crosshair()
            .on_mouse_move(move |event, _, cx| {
                moved.update(cx, |this, cx| {
                    let choice = this.choice_at(event.position);
                    this.choose(choice, cx);
                });
            })
            // A key press would otherwise end the hover and clear the side it just picked.
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(move |inside, _, cx| {
                if !inside {
                    left.update(cx, |this, cx| this.choose(None, cx));
                }
            })
            .on_click(move |event, window, cx| {
                clicked.update(cx, |this, cx| {
                    let choice = this.choice_at(event.position());
                    this.commit_choice(choice, window, cx);
                });
            })
            .on_mouse_down(MouseButton::Right, move |_, window, cx| {
                cx.stop_propagation();
                right.update(cx, |this, cx| this.cancel_placing(window, cx));
            })
            .children(preview)
            .child(
                div()
                    .absolute()
                    .bottom(CAPTION_INSET)
                    .left(CAPTION_INSET)
                    .right(CAPTION_INSET)
                    .flex()
                    .justify_center()
                    .child(caption),
            )
            // After the caption, so Tab moves from Cancel to the first tile.
            .children(targets),
    )
}
