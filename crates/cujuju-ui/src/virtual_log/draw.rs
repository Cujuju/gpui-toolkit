use super::{Direction, RowMenu, VirtualLog};
use crate::theme::theme;
use gpui::{
    AnyElement, AvailableSpace, Bounds, Context, MouseButton, Pixels, Role, Window, div, point,
    prelude::*, px, size,
};
use std::collections::BTreeMap;

impl VirtualLog {
    fn row(&self, key: String, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active() == Some(&key);
        let menu = key.clone();
        let t = theme(w, cx);
        div()
            .id(key.clone())
            .w_full()
            .role(Role::ListBoxOption)
            .aria_selected(active)
            .when(active, |r| r.aria_active_descendant())
            .when(active && self.focus.is_focused(w), |r| {
                r.bg(t.accent.opacity(0.16))
            })
            .child((self.render_row)(&key, w, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, w, cx| {
                    if w.default_prevented() {
                        return;
                    }
                    s.current = Some(key.clone());
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, _, _, cx| {
                    cx.emit(RowMenu(menu.clone()));
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    pub(super) fn draw(
        &mut self,
        bounds: Bounds<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return vec![];
        }
        let width = bounds.size.width;
        self.log.resize(
            f32::from(width).into(),
            f32::from(bounds.size.height).into(),
        );
        let space = size(AvailableSpace::Definite(width), AvailableSpace::MaxContent);
        let mut rows = BTreeMap::new();
        // Refining a jump or shrinking estimates can expose additional rows before the first paint.
        loop {
            let mut measured = Vec::new();
            for i in self.log.drawn() {
                if rows.contains_key(&i) {
                    continue;
                }
                let key = self.log.rows().key(i).unwrap();
                let mut row = self.row(key.to_owned(), w, cx);
                let height = row.layout_as_root(space, w, cx).height;
                measured.push((key.to_owned(), f64::from(f32::from(height))));
                rows.insert(i, (row, height));
            }
            if measured.is_empty() {
                break;
            }
            self.log
                .measure(measured.iter().map(|(k, h)| (k.as_str(), *h)));
        }
        for direction in [Direction::Older, Direction::Newer] {
            if let Some(request) = self.log.check_page(direction) {
                cx.emit(request);
            }
        }
        let mut elements = Vec::new();
        for (i, (mut row, height)) in rows {
            if !self.log.drawn().contains(&i) {
                continue;
            }
            let key = self.log.rows().key(i).unwrap();
            let y = bounds.bottom() - px(self.log.bottom_of(key).unwrap() as f32) - height;
            row.prepaint_at(w.pixel_snap_point(point(bounds.left(), y)), w, cx);
            elements.push(row);
        }
        elements
    }
}
