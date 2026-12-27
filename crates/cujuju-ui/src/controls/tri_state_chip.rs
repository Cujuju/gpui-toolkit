//! A filter chip that is unselected, included or excluded.

use super::support::{DISABLED_OPACITY, TextDirection, focus_ring, row};
use crate::{a11y::A11yDisabledExt, hooks::FocusScrollExt, theme::theme};
use cujuju_core::{TriState, chips::ChipMode};
use gpui::{
    AnyElement, App, Background, Div, ElementId, FontWeight, Interactivity, Role, SharedString,
    Stateful, StyleRefinement, Window, div, pattern_slash, prelude::*, px, rems,
};
use std::rc::Rc;

const TINT: f32 = 0.15;
const HOVER_TINT: f32 = 0.25;
const HATCH_TINT: f32 = 0.3;
const HATCH_HOVER_TINT: f32 = 0.45;
const HATCH_STRIPE: f32 = 4.;
const HATCH_GAP: f32 = 6.;
const PADDING_X: f32 = 10.;
const PADDING_Y: f32 = 5.;
const RADIUS: f32 = 6.;
const FONT_SIZE_REMS: f32 = 0.875;
/// Fits one mark and a space. Wider custom marks clip.
const GLYPH_COLUMN_REMS: f32 = 1.15 * FONT_SIZE_REMS;
const STRIKE_WIDTH: f32 = 1.;
const STRIKE_KNOCKOUT: f32 = 0.5;
const CUT_WIDTH: f32 = 2.;
const BADGE_SIZE: f32 = 13.;
const BADGE_FONT_SCALE: f32 = 0.7;
const RAIL_WIDTH: f32 = 3.;
const GROUP: &str = "tri-state-chip";
const INCLUDED_MARK: &str = "✓";
const EXCLUDED_MARK: &str = "✗";

/// How a chip shows its state. Only `Glyph` takes room in the layout.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ChipIndicator {
    /// A leading mark in a column that is always reserved.
    Glyph,
    /// A line through an excluded label.
    Strike,
    /// A gap through an excluded label.
    Cut,
    /// Stripes behind an excluded label.
    #[default]
    Hatch,
    /// Underline included, strike excluded.
    Marks,
    /// A mark on the corner.
    Badge,
    /// A bar on the leading edge.
    Rail,
    /// Color only.
    Tint,
}

type OnCycle = Rc<dyn Fn(&TriState, &mut Window, &mut App)>;

/// A controlled filter button. The owner applies the proposed state and requests a render.
#[derive(IntoElement)]
pub struct TriStateChip {
    base: Stateful<Div>,
    label: SharedString,
    content: Option<AnyElement>,
    accessible_label: Option<SharedString>,
    state: TriState,
    next: TriState,
    on_cycle: OnCycle,
    disabled: bool,
    tab_stop: bool,
    indicator: ChipIndicator,
    glyphs: [SharedString; 3],
    state_text: [SharedString; 2],
    hatch: (f32, f32),
    overlay: Option<AnyElement>,
}

pub fn tri_state_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: TriState,
    on_cycle: impl Fn(&TriState, &mut Window, &mut App) + 'static,
) -> TriStateChip {
    TriStateChip {
        base: div().id(id),
        label: label.into(),
        content: None,
        accessible_label: None,
        state,
        next: state.cycle(),
        on_cycle: Rc::new(on_cycle),
        disabled: false,
        tab_stop: true,
        indicator: ChipIndicator::default(),
        glyphs: ["".into(), INCLUDED_MARK.into(), EXCLUDED_MARK.into()],
        state_text: ["included".into(), "excluded".into()],
        hatch: (HATCH_STRIPE, HATCH_GAP),
        overlay: None,
    }
}

impl TriStateChip {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn indicator(mut self, indicator: ChipIndicator) -> Self {
        self.indicator = indicator;
        self
    }

    /// Replaces the order of states.
    #[must_use]
    pub fn cycle_with(mut self, next: impl FnOnce(TriState) -> TriState) -> Self {
        self.next = next(self.state);
        self
    }

    #[must_use]
    pub fn mode(self, mode: ChipMode) -> Self {
        self.cycle_with(|state| mode.next(state))
    }

    /// Marks for the unselected, included and excluded states, used by [`ChipIndicator::Glyph`].
    #[must_use]
    pub fn glyphs(mut self, glyphs: [impl Into<SharedString>; 3]) -> Self {
        self.glyphs = glyphs.map(Into::into);
        self
    }

    /// Words announced after the label for the included and excluded states.
    #[must_use]
    pub fn state_text(mut self, text: [impl Into<SharedString>; 2]) -> Self {
        self.state_text = text.map(Into::into);
        self
    }

    /// Stripe and gap widths in pixels for [`ChipIndicator::Hatch`].
    #[must_use]
    pub fn hatch(mut self, stripe: f32, gap: f32) -> Self {
        self.hatch = (stripe, gap);
        self
    }

    /// Shows this in place of the label text.
    #[must_use]
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// Replaces the label in the announced name. The state is still announced.
    #[must_use]
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    /// Leaves the chip focusable but out of the tab order, for groups with one tab stop.
    #[must_use]
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// Adds an absolutely positioned child.
    pub(super) fn overlay(mut self, overlay: impl IntoElement) -> Self {
        self.overlay = Some(overlay.into_any_element());
        self
    }
}

impl Styled for TriStateChip {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for TriStateChip {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for TriStateChip {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Applied last, so the owner's styles win over the chip's own.
        let overrides = std::mem::take(self.base.style());
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let selected = self.state != TriState::Unselected;
        let excluded = self.state == TriState::Excluded;
        let interactive = !self.disabled;
        let color = match self.state {
            TriState::Unselected => palette.text,
            TriState::Included => palette.green,
            TriState::Excluded => palette.red,
        };
        let name = self.accessible_label.unwrap_or_else(|| self.label.clone());
        let name = match self.state {
            TriState::Unselected => name,
            TriState::Included => format!("{name}, {}", self.state_text[0]).into(),
            TriState::Excluded => format!("{name}, {}", self.state_text[1]).into(),
        };
        let resting = palette.surface.blend(color.opacity(TINT));
        let hovered = palette.surface.blend(color.opacity(HOVER_TINT));
        let column = self.indicator == ChipIndicator::Glyph
            && self.glyphs.iter().any(|glyph| !glyph.is_empty());
        let glyph = self.glyphs[match self.state {
            TriState::Unselected => 0,
            TriState::Included => 1,
            TriState::Excluded => 2,
        }]
        .clone();
        let shift = rems(
            if rtl {
                GLYPH_COLUMN_REMS
            } else {
                -GLYPH_COLUMN_REMS
            } / 2.,
        );
        let centered = column && glyph.is_empty();

        // A band in the chip's own color erases the text around the line.
        let across = |height: f32, line: bool| {
            div().absolute().inset_0().flex().items_center().child(
                div()
                    .w_full()
                    .h(px(height))
                    .flex()
                    .items_center()
                    .bg(resting)
                    .when(interactive, |band| {
                        band.group_hover(GROUP, |s| s.bg(hovered))
                    })
                    .when(line, |band| {
                        band.child(div().w_full().h(px(STRIKE_WIDTH)).bg(color))
                    }),
            )
        };
        let mark = match self.indicator {
            ChipIndicator::Strike | ChipIndicator::Marks if excluded => {
                Some(across(STRIKE_WIDTH + 2. * STRIKE_KNOCKOUT, true))
            }
            ChipIndicator::Cut if excluded => Some(across(CUT_WIDTH, false)),
            _ => None,
        };
        let label = div()
            .relative()
            .when(centered, |label| label.left(shift))
            .when(
                self.indicator == ChipIndicator::Marks && self.state == TriState::Included,
                |label| label.underline(),
            )
            .child(
                self.content
                    .unwrap_or_else(|| self.label.into_any_element()),
            )
            .children(mark);

        let (stripe, gap) = self.hatch;
        let hatch = |tint: f32| -> Background { pattern_slash(color.opacity(tint), stripe, gap) };
        let decoration = match self.indicator {
            ChipIndicator::Hatch if excluded => Some(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(RADIUS - 1.))
                    .bg(hatch(HATCH_TINT))
                    .when(interactive, |tape| {
                        tape.group_hover(GROUP, |s| s.bg(hatch(HATCH_HOVER_TINT)))
                    }),
            ),
            ChipIndicator::Rail if selected => Some(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .map(|rail| if rtl { rail.right_0() } else { rail.left_0() })
                    .w(px(RAIL_WIDTH))
                    .map(|rail| {
                        let radius = px(RADIUS - 1.);
                        if rtl {
                            rail.rounded_r(radius)
                        } else {
                            rail.rounded_l(radius)
                        }
                    })
                    .bg(color),
            ),
            _ => None,
        };
        let badge = (self.indicator == ChipIndicator::Badge && selected).then(|| {
            let overhang = px(-BADGE_SIZE / 3.);
            div()
                .absolute()
                .top(px(-BADGE_SIZE / 2.))
                .map(|badge| {
                    if rtl {
                        badge.left(overhang)
                    } else {
                        badge.right(overhang)
                    }
                })
                .size(px(BADGE_SIZE))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(BADGE_SIZE * BADGE_FONT_SCALE))
                .line_height(px(BADGE_SIZE))
                .text_color(palette.bg)
                .bg(color)
                .child(if excluded {
                    EXCLUDED_MARK
                } else {
                    INCLUDED_MARK
                })
        });

        let (on_cycle, next) = (self.on_cycle, self.next);
        let mut chip = self
            .base
            .group(GROUP)
            .relative()
            .flex_none()
            .map(|chip| if rtl { chip.flex_row_reverse() } else { chip })
            .flex()
            .items_center()
            .px(px(PADDING_X))
            .py(px(PADDING_Y))
            .rounded(px(RADIUS))
            .border_1()
            .border_color(color)
            .text_color(color)
            .text_size(rems(FONT_SIZE_REMS))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .role(Role::Button)
            .aria_label(name)
            .aria_toggled(selected.into())
            .report_disabled(self.disabled)
            .when(selected, |chip| chip.bg(color.opacity(TINT)))
            .children(decoration)
            .children(self.overlay)
            .when(column, |chip| {
                chip.child(
                    row(rtl)
                        .w(rems(GLYPH_COLUMN_REMS))
                        .flex_none()
                        .overflow_hidden()
                        .child(glyph),
                )
            })
            .child(label)
            .children(badge);
        chip = if interactive {
            chip.focusable()
                .tab_stop(self.tab_stop)
                .cursor_pointer()
                .hover(move |style| {
                    if selected {
                        style.bg(color.opacity(HOVER_TINT))
                    } else {
                        style.border_color(palette.accent)
                    }
                })
                .focus_visible(move |style| style.shadow(focus_ring(color)))
        } else {
            chip.cursor_not_allowed().opacity(DISABLED_OPACITY)
        };
        chip.style().refine(&overrides);
        // A disabled chip still keeps its clicks from reaching the row behind it.
        chip.on_click(move |_, window, cx| {
            cx.stop_propagation();
            if interactive {
                on_cycle(&next, window, cx);
            }
        })
        .reveal_on_focus()
    }
}
