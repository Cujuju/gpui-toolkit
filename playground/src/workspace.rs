//! Tiles, docks and path columns, each kept alive while another section shows.
mod dock;
mod files;
mod tiling;

use crate::{button, log::EventLog};
use cujuju_ui::{hooks::FocusScrollExt, theme::theme};
use dock::DockDemo;
use files::FilesDemo;
use gpui::{AnyView, App, Context, Entity, FocusHandle, ScrollHandle, Window, div, prelude::*};
use tiling::TilingDemo;

pub fn demo(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Workspace::new(window, cx)).into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Tiles,
    Dock,
    Files,
}

struct Workspace {
    focus: FocusHandle,
    section: Section,
    tiles: Entity<TilingDemo>,
    dock: Entity<DockDemo>,
    files: Entity<FilesDemo>,
    log: Entity<EventLog>,
    scroll: ScrollHandle,
}

impl Workspace {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let log = cx.new(|_| EventLog::default());
        let scroll = crate::page_scroll(cx);
        Self {
            focus,
            section: Section::Tiles,
            tiles: cx.new(|cx| TilingDemo::new(log.clone(), scroll.clone(), window, cx)),
            dock: cx.new(|cx| DockDemo::new(log.clone(), window, cx)),
            files: cx.new(|cx| FilesDemo::new(log.clone(), window, cx)),
            log,
            scroll,
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let sections = [
            ("section-tiles", "Tiles", Section::Tiles),
            ("section-dock", "Dock", Section::Dock),
            ("section-files", "Path columns", Section::Files),
        ];
        let tabs = sections.map(|(id, label, section)| {
            button(id, label, t, self.section == section).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.section = section;
                    cx.notify();
                },
            ))
        });
        div()
            .id("workspace-page")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(t.bg)
            .text_color(t.text)
            .text_sm()
            .child(div().flex().flex_none().gap_2().children(tabs))
            .child(match self.section {
                Section::Tiles => self.tiles.clone().into_any_element(),
                Section::Dock => self.dock.clone().into_any_element(),
                Section::Files => self.files.clone().into_any_element(),
            })
            .child(self.log.clone())
            .follow_focus(&self.scroll)
    }
}

#[cfg(test)]
mod tests;
