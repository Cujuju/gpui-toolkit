use super::EscapeOwner;
use gpui::{
    App, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, Keystroke,
    Modifiers, MouseDownEvent, Pixels, Point, ScrollEvent, Styled, Window, canvas,
};
use std::rc::Rc;

pub struct Hotkey {
    modifiers: Modifiers,
    key: String,
}

impl Hotkey {
    pub fn new(combo: &str) -> Self {
        let mut modifiers = Modifiers::default();
        let mut key = "";
        let combo = combo.to_lowercase();
        for part in combo.split('+').map(str::trim) {
            match part {
                "" => {}
                "ctrl" | "control" => modifiers.control = true,
                "shift" => modifiers.shift = true,
                "option" | "alt" => modifiers.alt = true,
                "meta" | "command" | "cmd" => modifiers.platform = true,
                "arrowup" => key = "up",
                "arrowdown" => key = "down",
                "arrowleft" => key = "left",
                "arrowright" => key = "right",
                "return" => key = "enter",
                "esc" => key = "escape",
                "plus" => key = "+",
                _ => key = part,
            }
        }
        Self {
            modifiers,
            key: key.to_owned(),
        }
    }

    /// Use with GPUI capture or bubble listeners for either key phase.
    pub fn matches(&self, stroke: &Keystroke, window: &Window) -> bool {
        let mut modifiers = stroke.modifiers;
        // GPUI folds Shift into printable symbols on macOS. The window still tracks the physical modifier.
        if let Ok(ch) = stroke.key.parse::<char>()
            && !ch.is_ascii_alphabetic()
        {
            modifiers.shift |= window.modifiers().shift;
        }
        !self.key.is_empty()
            && self.modifiers == modifiers
            && (stroke.key.eq_ignore_ascii_case(&self.key)
                || stroke.key_char.as_ref().is_some_and(|c| {
                    c.to_lowercase() == self.key || (self.key == "space" && c == " ")
                }))
    }

    pub fn handle(
        &self,
        stroke: &Keystroke,
        enabled: bool,
        prevent_default: bool,
        window: &mut Window,
    ) -> bool {
        if !enabled || !self.matches(stroke, window) {
            return false;
        }
        if prevent_default {
            window.prevent_default();
        }
        true
    }
}

pub fn escape_pressed(event: &KeyDownEvent, window: &Window) -> bool {
    event.keystroke.key == "escape" && !window.default_prevented()
}

impl EscapeOwner {
    /// Attach to the focus ancestor shared by the panel, its anchor, and external targets.
    pub fn route<E: InteractiveElement>(
        &self,
        element: E,
        owned: Vec<FocusHandle>,
        callback: impl Fn(&mut Window, &mut App) + 'static,
    ) -> E {
        let owner = self.clone();
        let callback = Rc::new(callback);
        let capture = callback.clone();
        let bubble = self.clone();
        element
            .capture_key_down(move |e, w, cx| {
                if escape_pressed(e, w) && !owned.iter().any(|f| f.contains_focused(w, cx)) {
                    owner.dismiss(w, cx, |w, cx| capture(w, cx));
                }
            })
            .on_key_down(move |e, w, cx| {
                if escape_pressed(e, w) {
                    bubble.dismiss(w, cx, |w, cx| callback(w, cx));
                }
            })
    }
}

pub fn contains(bounds: &[Bounds<Pixels>], point: Point<Pixels>) -> bool {
    bounds.iter().any(|b| b.contains(&point))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutsideEvent {
    Press(Point<Pixels>),
    Scroll(Point<Pixels>),
}

impl EscapeOwner {
    /// Paint only while mounted. Registration after paint excludes the opening press.
    /// The first bound is the panel. Additional bounds such as anchors exempt only presses.
    pub fn outside(
        &self,
        suppress: impl Fn(OutsideEvent) -> bool + 'static,
        callback: impl Fn(OutsideEvent, &mut Window, &mut App) + 'static,
    ) -> gpui::Canvas<()> {
        let owner = self.clone();
        let dispatch = Rc::new(move |event: OutsideEvent, w: &mut Window, cx: &mut App| {
            if !owner.is_open() {
                return;
            }
            let position = match event {
                OutsideEvent::Press(p) | OutsideEvent::Scroll(p) => p,
            };
            let inside = owner.inside(event);
            if !inside && !owner.owns_above(position) && !suppress(event) {
                callback(event, w, cx);
            }
        });
        canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                let touch = dispatch.clone();
                w.on_mouse_event(move |e: &gpui::TouchDragEvent, phase, w, cx| {
                    if phase.capture() && e.phase == gpui::TouchPhase::Started {
                        touch(OutsideEvent::Press(e.position), w, cx);
                    }
                });
                let press = dispatch.clone();
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if phase.capture() {
                        press(OutsideEvent::Press(e.position), w, cx);
                    }
                });
                w.on_mouse_event(move |e: &ScrollEvent, phase, w, cx| {
                    if phase.capture() {
                        dispatch(OutsideEvent::Scroll(e.position), w, cx);
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurement {
    pub bounds: Bounds<Pixels>,
    pub visible: Bounds<Pixels>,
}
impl Measurement {
    pub fn ratio(self) -> f32 {
        let area = |b: Bounds<Pixels>| f32::from(b.size.width) * f32::from(b.size.height);
        let total = area(self.bounds);
        if total > 0. {
            area(self.visible) / total
        } else {
            0.
        }
    }
    pub fn intersects(self, threshold: f32) -> bool {
        self.ratio() > 0. && self.ratio() >= threshold
    }
}

/// Place inside a relative parent to observe its live bounds and intersection with every ancestor clip.
pub fn measure(
    callback: impl FnOnce(Measurement, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        move |bounds, w, cx| {
            let visible = bounds
                .intersect(&w.content_mask().bounds)
                .intersect(&w.visual_viewport_bounds());
            callback(Measurement { bounds, visible }, w, cx);
        },
        |_, _, _, _| (),
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Re-evaluate window predicates in render. Each subscription expires with the view.
pub fn observe_window<T: 'static>(window: &mut Window, cx: &mut Context<T>) {
    cx.observe_window_activation(window, |_, _, cx| cx.notify())
        .detach();
    cx.observe_window_visibility(window, |_, _, _, cx| cx.notify())
        .detach();
    cx.observe_window_bounds(window, |_, _, cx| cx.notify())
        .detach();
    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
        .detach();
}

#[cfg(test)]
mod tests {
    use super::Hotkey;
    use gpui::{Keystroke, TestAppContext};

    #[gpui::test]
    fn hotkeys_match_aliases_and_exact_modifiers(cx: &mut TestAppContext) {
        cx.add_empty_window().update(|w, _| {
            for (combo, key) in [
                ("Control + SHIFT+k", "shift-ctrl-k"),
                ("option+Command+return", "cmd-alt-enter"),
                ("esc", "escape"),
                ("space", "space"),
                ("arrowup", "up"),
                ("down", "down"),
                ("shift+plus", "shift-+"),
            ] {
                assert!(
                    Hotkey::new(combo).matches(&Keystroke::parse(key).unwrap(), w),
                    "{combo}"
                );
            }
            let key = Keystroke::parse("ctrl-k").unwrap();
            for combo in ["k", "ctrl", "ctrl+shift+k", "cmd+k", ""] {
                assert!(!Hotkey::new(combo).matches(&key, w));
            }
        });
    }

    #[gpui::test]
    fn shifted_symbols_match_only_when_shift_is_held(cx: &mut TestAppContext) {
        let cx = &mut cx.add_empty_window();
        for (name, symbol) in [("plus", "+"), ("?", "?")] {
            let stroke = Keystroke {
                key: symbol.into(),
                key_char: Some(symbol.into()),
                ..Default::default()
            };
            let key = Hotkey::new(&format!("shift+{name}"));
            cx.simulate_modifiers_change(gpui::Modifiers::none());
            cx.update(|w, _| {
                assert!(!key.handle(&stroke, true, false, w));
            });
            cx.simulate_modifiers_change(gpui::Modifiers::shift());
            cx.update(|w, _| {
                assert!(key.handle(&stroke, true, false, w));
                assert!(!Hotkey::new(name).handle(&stroke, true, false, w));
                assert!(
                    !Hotkey::new(&format!("ctrl+shift+{name}")).handle(&stroke, true, false, w)
                );
            });
        }
    }
}
