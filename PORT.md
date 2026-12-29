# SolidJS port register

Baseline [Cujuju/solidjs-toolkit at 95b18f5](https://github.com/Cujuju/solidjs-toolkit/tree/95b18f5a13b552f93ab73a9059c32b6c3b9c74cf/packages).
The inventory covers all 26 package manifests. Behavior discovery continues as each package is audited.
An unchecked item includes unverified work. Check a behavior only with linked evidence.
Split entries when individual cases have different outcomes. Record exclusions with a reason.

## [1. Foundation and native playground](https://github.com/Cujuju/gpui-toolkit/issues/2)

- [x] Direct GPUI and gpui_platform, page remounting, appearance and keyboard navigation. [Shell](playground/src/main.rs) and [filter interaction tests](playground/src/filters.rs)
- [x] Clipped, scrolling, narrow, bottom and right-edge parents. [Fixtures](playground/src/fixtures.rs) and [GPUI tests](playground/src/fixture_tests.rs)
- [x] Newest-first event log with millisecond UTC stamps, compact payloads, 300-entry limit and clear. [Log and test](playground/src/log.rs)
- [x] Hotkey aliases and modifiers, window activation, visibility, responsive width, appearance and measured intersections. [Window hooks](crates/cujuju-ui/src/hooks/events.rs), [tests](crates/cujuju-ui/src/hooks/tests.rs) and [live demo](playground/src/foundation.rs)
- [x] Trailing values and callbacks, cancel, flush, frame supersession, async success, error, reset and stale results. [Timers](crates/cujuju-ui/src/hooks/timing.rs) and [clock tests](crates/cujuju-ui/src/hooks/tests.rs)
- [x] JSON settings, missing and corrupt files, unavailable storage, nullable values and ordered maps and sets with custom string codecs. [Settings](crates/cujuju-core/src/settings.rs) and [round trips](crates/cujuju-core/tests/foundation.rs)
- [x] Reserved viewport edges, outside presses and scrolling, opener ancestry, transparent hints, editor precedence, veto and one dismissal per Escape. [Ownership](crates/cujuju-ui/src/hooks/escape.rs), [stack tests](crates/cujuju-ui/src/hooks/tests.rs) and [fixture tests](playground/src/fixture_tests.rs)
- [x] Release, lost release, Escape, context menu, blur, touch cancellation, lost capture, disposal and trailing click suppression. [Tracking](crates/cujuju-ui/src/hooks/tracking.rs) and [GPUI dispatch tests](playground/src/fixture_tests.rs)
- [x] [Host inputs](https://github.com/Cujuju/gpui-toolkit/issues/82) preserve modified Enter and share one row height for fitting, painting and hit testing. [Embedding tests](crates/cujuju-ui/src/input/embed_tests.rs)
- [x] Single-line grapheme editing, pointer and keyboard selection, clipboard, history, UTF-16 composition, range geometry and hit testing. [Editor tests](crates/cujuju-core/tests/foundation.rs) and [GPUI input tests](crates/cujuju-ui/src/input/tests.rs)

macOS native run with isolated settings confirmed note, page and light-theme restoration
after restart, selection, undo, debounce, async completion, the clipped and edge panels,
Escape cancellation and a separate subsequent click. The [dark tokens](crates/cujuju-ui/src/theme.rs)
follow the pinned shell. Light is a native companion palette. GPUI supplies touch identity
and keyboard dispatch. Lost capture is detected on the next pointer event. The clipboard
and IME range tests use GPUI's test platform. Physical IME candidate windows and the
Windows and Linux runs are covered in the [parity audit](docs/parity-audit.md).

## [2. Surfaces and overlays](https://github.com/Cujuju/gpui-toolkit/issues/3)

- [x] Slider value text, thumb travel and disabling during a drag. [Tests](crates/cujuju-ui/tests/overlays/glass.rs)
- [x] `glass`: panel and menu palettes, host overrides, readable ink on light and dark tints, five presets, tint sliders and saved values. [Surfaces](crates/cujuju-ui/src/glass.rs), [tint model and tests](crates/cujuju-core/src/glass.rs) and [GPUI tests](crates/cujuju-ui/tests/overlays/glass.rs)
- [x] `glass`: platform check, request for window blur, and opaque surfaces where GPUI cannot ask for it. [Surfaces](crates/cujuju-ui/src/glass.rs), [tests](crates/cujuju-ui/tests/overlays/glass.rs) and [live toggle](playground/src/surfaces.rs)
- [x] `glass`: confirm by eye that the desktop is blurred behind a window on Windows, in [#41](https://github.com/Cujuju/gpui-toolkit/issues/41#issuecomment-8114396918) (Windows 10 Build 19045 `SetWindowCompositionAttribute`, distinct from Windows 11 Mica). [macOS passed](docs/parity-audit.md#evidence-matrix).
- [x] `glass-menu`: title, long title, header actions, close control, plain surface, pinned content, footer and scrolling body. [Menu shell](crates/cujuju-ui/src/glass.rs) and [tests](crates/cujuju-ui/tests/overlays/glass.rs)
- [x] `anchored-popover`: eight placements, centering, side anchors, clamping, reserved edges and anchor exclusion. [Popover](crates/cujuju-ui/src/popover.rs), [placement tests](crates/cujuju-core/src/overlay/placement.rs) and [GPUI tests](crates/cujuju-ui/tests/overlays/popover.rs)
- [x] `anchored-popover`: nested ownership, Escape in opening order, children closing with their parent, dismissal veto, focus return, one shown callback per opening, and hiding while the anchor is clipped or removed. [Popover](crates/cujuju-ui/src/popover.rs), [layers](crates/cujuju-ui/src/layer.rs) and [tests](crates/cujuju-ui/tests/overlays/popover.rs)
- [x] `alert-dialog`: host style limits, Cancel focus, focus containment and return, stacked dialogs, accessible name and description. [Dialog](crates/cujuju-ui/src/alert_dialog.rs) and [tests](crates/cujuju-ui/tests/overlays/dialog.rs)
- [x] `alert-dialog`: page key bindings, key and pointer listeners and running drags, by mouse or touch, stop while it is open. A drag pressed before cannot start beneath it, even if its release was missed, and a dialog that moves into a window ends the drags there. Drags in another window go on until the window with the dialog is in use again. Page keys also stay off while a popover without focus lies over the dialog. Window shortcuts such as Alt+F4 still work. [Dialog](crates/cujuju-ui/src/alert_dialog.rs), [tests](crates/cujuju-ui/tests/overlays/dialog.rs), [key tests](crates/cujuju-ui/tests/overlays/keys.rs), [touch tests](crates/cujuju-ui/tests/overlays/touch.rs) and [window tests](crates/cujuju-ui/tests/overlays/windows.rs)
- [x] `alert-dialog`: Enter and Space act once per physical press. Each key is followed on its own ([#57](https://github.com/Cujuju/gpui-toolkit/issues/57)), so one held since an earlier opening, another dialog, a covering surface, a failed attempt, the page or another window or app does nothing until it is released, also in a dialog created later. [Held keys](crates/cujuju-core/src/overlay/keys.rs), [window watch](crates/cujuju-ui/src/layer/keys.rs), [dialog](crates/cujuju-ui/src/alert_dialog.rs), [key tests](crates/cujuju-ui/tests/overlays/keys.rs) and [window tests](crates/cujuju-ui/tests/overlays/windows.rs)
- [x] `alert-dialog` by touch ([#52](https://github.com/Cujuju/gpui-toolkit/issues/52)): a tap counts only if the touch began on that button in the same opening, while the button could act, and the dialog has stayed on screen in that window since. Dialog text still scrolls by touch. [Touch start](crates/cujuju-ui/src/layer.rs) and [touch tests](crates/cujuju-ui/tests/overlays/touch.rs)
- [x] `alert-dialog`: pending, failed and retried confirmation, and results that arrive after closing. [Dialog](crates/cujuju-ui/src/alert_dialog.rs) and [tests](crates/cujuju-ui/tests/overlays/dialog.rs)
- [x] `context-menu`: cursor and trigger placement, hold-to-confirm rows, reserved edges, checks, disabled reasons, button rows, sliders, headers and custom rows. [Menu](crates/cujuju-ui/src/context_menu.rs) and [tests](crates/cujuju-ui/tests/overlays/menu.rs)
- [x] `context-menu`: nested hover timing, diagonal travel, flipped submenus, search, keyboard navigation, and focus as submenus open and close. A submenu closes when its row is filtered out. An entry runs only for a press or tap that began on it, not on a neighbor, a disabled row or one it replaced. [Menu](crates/cujuju-ui/src/context_menu.rs), [touch tests](crates/cujuju-ui/tests/overlays/touch.rs), [hover model](crates/cujuju-core/src/overlay/submenu.rs) and [tests](crates/cujuju-ui/tests/overlays/menu.rs)
- [x] `kv-tooltip`: styled key/value rows, hover intent, delayed dismissal, keyboard focus, frozen values, anchored placement, stable edge clamping, and Escape only while a panel is on screen. Extra content may be empty, and a tooltip with neither rows nor content stays closed. [Tooltip](crates/cujuju-ui/src/tooltip.rs), [intent model](crates/cujuju-core/src/overlay/hover.rs) and [tests](crates/cujuju-ui/tests/overlays/tooltip.rs)
- [x] Overlays with a dock: dialogs cover floating panels and end running drags, a held Space leaves no pan behind, popovers and tooltips keep the floating panel they came from, and popovers work in detached panels. [Layers](crates/cujuju-ui/src/layer.rs) and [tests](crates/cujuju-ui/tests/overlays/dock.rs)
- [x] Hints beside dialogs ([#25](https://github.com/Cujuju/gpui-toolkit/issues/25)): a dialog covers pending and visible hints of the page, including dock hints, disabled menu reasons, key and value tooltips and any GPUI tooltip built with `native_tooltip`. The pattern workshop counts as a dialog. Hints above the dialog and in other windows still show. [Wrapper](crates/cujuju-ui/src/tooltip.rs) and [tests](crates/cujuju-ui/tests/overlays/hint.rs). Editable rows and segments have [their own](crates/cujuju-ui/src/controls/tests/editable.rs) [tests](crates/cujuju-ui/src/controls/tests/simple.rs), and an X11 run covered the row that showed the problem.
- [x] Surfaces that are open but not drawn ([#36](https://github.com/Cujuju/gpui-toolkit/issues/36)): inside a parent hidden with `display: none`, or while its anchor is clipped, a dialog, popover, menu or tooltip takes no keys and gives focus back. It returns in order when it is drawn again, and a dialog then starts on Cancel. Focus never returns into a hidden surface, whatever order nested ones are hidden in, and a field that takes focus as a popover is hidden keeps it. A dialog also keeps focus inside after it moves to another window. A panel that was hidden for a while changes nothing about where the surfaces around it return focus ([#60](https://github.com/Cujuju/gpui-toolkit/issues/60), [tests](crates/cujuju-ui/src/controls/tests/stacks.rs)). If the field that focus returns to is gone once a surface has closed, the surface that held it gets focus instead, or nothing when it was on the page ([tests](crates/cujuju-ui/tests/overlays/absent.rs)). [Lifecycle](crates/cujuju-ui/src/layer/presence.rs), [tests](crates/cujuju-ui/tests/overlays/hidden.rs) and [return order](crates/cujuju-ui/tests/overlays/returning.rs)
- [x] Overlapping stacks of nested popovers ([#48](https://github.com/Cujuju/gpui-toolkit/issues/48)): a dialog above them takes its own presses, also when they sit inside another `gpui::deferred`, in a cached view, or opened in the same update. Without a dialog, the panel painted on top takes the press and stays open. Deeper stacks are hidden beneath a dialog instead of covering it. The dialog also covers what the innermost popover defers itself, and popovers in a cached view that moves into deferred content. No press, release or scroll goes past a dialog to what is beneath it. [Rounds](crates/cujuju-ui/src/layer/rounds.rs), [tests](crates/cujuju-ui/tests/overlays/rounds.rs), [tests without room](crates/cujuju-ui/tests/overlays/room.rs) [tests with deferred content](crates/cujuju-ui/tests/overlays/clearance.rs) and [press tests](crates/cujuju-ui/tests/overlays/presses.rs)
- [x] `alert-dialog`: Confirm runs only while the whole button and a line of the text are in view, and neither button takes a key while a newer surface is in front. A press counts only if it began on that button in the same opening, while the button could act. Focus returns to the page when a surface closes before it is drawn, or beneath a dialog that was opened from it. [Dialog](crates/cujuju-ui/src/alert_dialog.rs), [focus return](crates/cujuju-ui/src/layer/focus.rs), [its target](crates/cujuju-ui/src/layer/return_focus.rs), [tests](crates/cujuju-ui/tests/overlays/focus.rs) and [press tests](crates/cujuju-ui/tests/overlays/presses.rs)

The [Surfaces page](playground/src/surfaces.rs) ran natively on Windows 11 in the dark and
light themes with isolated settings. Window captures confirmed nested popovers, a popover
opened from a clipped list, submenus, search, slider keys, pending, failed and retried
confirmation, focus return, tooltips and the saved tint. Input was posted to the window as
messages. The remote session had no visible desktop, so captures show translucent surfaces
in the blurred window but not the blur itself. macOS and Linux were not run in this phase.

GPUI blurs only what lies behind a window. Menus inside a window are therefore opaque, and
blur strength and backdrop saturation have no controls, though saved values are kept.
Surfaces beneath an open dialog are inert, so a press in the dialog does not dismiss them.
Menus also move with the Up, Down, Home and End keys. Hosts store the tint JSON themselves.

GPUI places floating surfaces in ten rounds, one for each level of nesting, and two are left for
content that needs its own. Newer popovers are on top as long as the rounds allow, such as with
six pairs, or two stacks of four. Past that, an older nested popover may lie above a newer one,
but the one painted on top is always the one that takes the press. Nothing older is placed above
a dialog. What has no round left beneath it, such as the ninth popover of one stack, stays open
but hidden until the dialog closes, and so does what would need an eleventh round. Two limits
remain, both in content that a host queues with `gpui::deferred`. GPUI still panics when such
content itself passes ten rounds, for example inside the tenth popover of a stack, or when a
cached view with ten nested popovers moves into deferred content, because GPUI reuses it without
running any of our code. Content that reaches the ninth round without a popover there, such as
when it is deferred twice inside the seventh one, can lie above the hit area of a dialog. The
dialog then ignores a press there, which reaches nothing beneath it either. Its keys still work.

Mount `drag_click_guard` at the window root, as before. Only from there are all ten rounds counted.
With it, a popover inside nine or more `gpui::deferred` elements may stay hidden. With just an
`AlertDialog` at the root, that begins at eight, and adding or removing many of them at once around
open popovers can pass ten rounds or leave a popover hidden until it is opened again. GPUI reuses a cached view with the order it had, so while two or more surfaces are
open, a frame that reuses one of them is drawn once more without reuse. If the view has moved into
deferred content, a press between those two frames still follows the old order, but a dialog that
is on screen lets nothing through.

If a page element with a click or drag listener is pressed before a dialog opens and the release never
reaches the window, its `on_hover` stays true beneath the dialog until the next click. If the
pointer first moves after the dialog closed, that press can also start its drag. GPUI has no way to
cancel it. This is tracked in [#61](https://github.com/Cujuju/gpui-toolkit/issues/61).

A tooltip trigger takes keyboard focus only with `.focusable()`, because GPUI does not report
whether its content already has a tab stop. For plain triggers whose text GPUI does not expose on
its own, hosts name the trigger group with `.aria_label(...)`. Because GPUI's public `AnyElement`
API cannot update a descendant's description, the rows are described on the trigger group rather
than a nested control; hosts append `describe_entries` to a wrapped control's own
`aria_description`. The remaining platform gaps are tracked in
[#58](https://github.com/Cujuju/gpui-toolkit/issues/58); screen-reader runs and remaining speech gaps
are recorded in the [parity audit](docs/parity-audit.md#evidence-matrix).

Call `track_activation_keys` while the app starts, and wrap each window's root in
`track_held_space`, so that dialogs also see Enter and Space released on the page. The
`drag_click_guard` there also notes when the window is left, for dialogs created later. Detached
dock panels do both themselves. Without these, or after the window was left, a dialog cannot know whether a key is still down. It then relies on the
platform to mark repeats. X11 does not, and a page binding for the key would run first, so in those
two cases the dialog ignores the key once, until it sees a release. If the key went down before the
app started and nothing has cast doubt on it, those two cases have no sign of it, so its first repeat
acts. Elsewhere the platform's mark stops it. A dialog reads that mark in a key listener, so capture
listeners around it see Enter and Space first and can stop them. Space that answered a dialog pans
nothing until it is released. If X11 loses that release, the next press does not pan either. A run of the Surfaces page of
`0a9c5a3` on Debian X11 (`Xvfb`, openbox) held each key while a dialog closed and reopened. More than
50 repeats on either button did nothing, the next press acted once, and no first press was lost. X11
with a page binding, and Wayland, were not run. GPUI 0.3.0 sends no touch events on
desktop, so touch is tested through its test platform only.

GPUI does not report whether the system accepted a blur request, so hosts should let users
turn it off. It also cannot hold back capture listeners, such as `capture_key_down` on a root
view, while a dialog is open. Those must do nothing while `AlertDialog::is_shown`. Key listeners must
also do nothing after `Window::default_prevented`, because GPUI calls the outermost one even for a
key that has already closed the dialog.

## [3. Workspace](https://github.com/Cujuju/gpui-toolkit/issues/4)

- [x] `tiling-window-manager` — fold inactive labels first, reserve overflow controls and delay unfolding at the boundary. [Model and tests](crates/cujuju-workspace/src/tab_strip.rs)
- [x] `tiling-window-manager` — normalize saved trees, enforce minimums, preserve or reflow neighbors and explain invalid placement. [Layout model](crates/cujuju-workspace/src/tiling/layout.rs), [saved trees](crates/cujuju-workspace/src/tiling/saved.rs), [tree tests](crates/cujuju-workspace/tests/tiling_tree.rs) and [layout tests](crates/cujuju-workspace/tests/tiling_layout.rs)
- [x] `tiling-window-manager` — resize, snap, align across layouts, show measurements, grow, push, scroll and restore after cancellation. [Resize](crates/cujuju-workspace/src/tiling/resize.rs) and [push](crates/cujuju-workspace/src/tiling/push.rs) models, [push tests](crates/cujuju-workspace/tests/tiling_push.rs), [drag view](crates/cujuju-ui/src/tiling/resize_drag.rs) and [GPUI tests](crates/cujuju-ui/tests/tiling_view.rs)
- [x] `tiling-window-manager` — dock, swap, group, reorder, fold and overflow tabs. Support host actions, outside drops and overlay reporting. [Edits](crates/cujuju-workspace/src/tiling/edits.rs), [tab strip](crates/cujuju-ui/src/tiling/tab_strip.rs) and [GPUI tests](crates/cujuju-ui/tests/tiling_view.rs)
- [x] `tiling-window-manager` — collapse, peek, expand siblings, keyboard placement and keyboard divider edits. [Collapse model](crates/cujuju-workspace/src/tiling/collapse.rs), [tree tests](crates/cujuju-workspace/tests/tiling_tree.rs), [placement layer](crates/cujuju-ui/src/tiling/placement.rs) and [GPUI tests](crates/cujuju-ui/tests/tiling_view.rs)
- [x] `accordion-dock` — vertical disclosure, horizontal rails, overflow, reordering, card layouts, content sizing and splitters. [Geometry tests](crates/cujuju-workspace/tests/dock_geometry.rs), [view](crates/cujuju-ui/src/dock/render.rs) and [GPUI tests](crates/cujuju-ui/tests/dock_view.rs)
- [x] `accordion-dock` — pinning, auto-hide timing, detail chains, breadcrumbs, panel menus, keyboard commands and saved layouts. [State](crates/cujuju-workspace/src/dock/state.rs), [state tests](crates/cujuju-workspace/tests/dock_state.rs) and [GPUI tests](crates/cujuju-ui/tests/dock_view.rs)
- [x] `accordion-dock` — preserve panel state through detach, window closure and redocking. Validate restored window bounds. [Windows](crates/cujuju-ui/src/dock/detach.rs), [saved bounds](crates/cujuju-workspace/src/dock/windows.rs) and [GPUI tests](crates/cujuju-ui/tests/dock_view.rs)

A Windows run of the [workspace page](playground/src/workspace.rs) with isolated settings
confirmed docking by drag, the resize readout, placement, tab icons, folding, both rail sides,
the overflow and panel menus, hover flyouts, pinning, vertical cards, path columns and both
appearances. A panel kept its click count through its own native window, that window's close
button and redocking. The dock layout returned after a restart. Input was posted to the window.
Holding Space and dragging panned the rail from one of its buttons. The focused button outside
the dock ignored that release and still answered the next Space. This needs the root element
wrapped in `track_held_space` and keyboard focus somewhere in the window. Touch drags have no
native desktop source in pinned GPUI 0.3.0 (`gpui_platform_linux`, `gpui_platform_windows`,
`gpui_platform_macos`, `gpui_platform_apple` emit no `PlatformInput::Touch`; only iOS and web do),
so workspace touch drags remain tracked in [#12](https://github.com/Cujuju/gpui-toolkit/issues/12)
and physical touch is unverified. Public `TouchEvent` dispatch tests in
[tiling_view](crates/cujuju-ui/tests/tiling_view.rs) and
[dock_view](crates/cujuju-ui/tests/dock_view.rs) confirm start, move, release, cancellation and
second contacts on tiles, dividers, rails and splitters leave mouse drags and click suppression
intact. A Debian X11 (`Xvfb`) probe and [dock_view](crates/cujuju-ui/tests/dock_view.rs) confirmed
GPUI 0.3.0 X11 repeats report `is_held: false`: without reactivation a spent Space stays spent,
while a repeat after deactivation and reactivation re-arms panning and lets release click the
focused control. Hosts draw peeking content from the tile's `peek` box. GPUI accessibility tree
tests in [dock_view.rs](crates/cujuju-ui/tests/dock_view.rs) verify via
`Window::debug_a11y_tree_json()` stable AccessKit IDs, accessible labels, `TabList`, `Tab` (`selected`
without `expanded`), `TabPanel` and `Region` nodes, column title buttons, overflowed and removed
panels, floated flyout dialogs, and detached window regions. The rail `TabList` also sets AccessKit
`multiselectable` via `A11ySubtreeBuilder::parent_node()` whenever multiple rail tabs can be
selected concurrently (`OpenPolicy::Multi`, multiple open rail tabs, or pinnable tabs without a
rail divider), though GPUI 0.3.0's debug JSON serializer omits `multiselectable`. Native `controls`
relations from rail tabs to real panel nodes remain blocked by GPUI 0.3.0
(`GlobalElementId::accesskit_node_id` and `A11ySubtreeBuilder::parent_id` are private,
`StatefulInteractiveElement` has no `aria_controls`, rail prepaint precedes trailing columns and
deferred flyouts, and `repair_tree_update` does not prune dangling `controls` targets) and stay
tracked in [#19](https://github.com/Cujuju/gpui-toolkit/issues/19). The macOS and Linux
desktop runs are in the [parity audit](docs/parity-audit.md).

## [4. Controls and flyouts](https://github.com/Cujuju/gpui-toolkit/issues/5)

- [x] [Menu placement and hover #90](https://github.com/Cujuju/gpui-toolkit/issues/90). [Inset anchors and independent pointer and keyboard selection](crates/cujuju-ui/src/controls/tests/pickers.rs) and [hover shielding during dismissal](crates/cujuju-ui/tests/overlays/menu.rs).
- [x] [Precision scrubbing #96](https://github.com/Cujuju/gpui-toolkit/issues/96). [Pointer capture, fractional motion, keyboard steps and accessibility](crates/cujuju-ui/tests/overlays/scrubber.rs). [Skribling recorder](https://github.com/Cujuju/Skribling/issues/284) matched all 102 macOS captures against `6141a59`.
- [x] [Markup controls #87](https://github.com/Cujuju/gpui-toolkit/issues/87). [Mixed slider previews and cancellation](crates/cujuju-ui/tests/overlays/glass.rs), [editor tab order](crates/cujuju-ui/tests/overlays/focus.rs), [select sizing and dismissal](crates/cujuju-ui/src/controls/tests/pickers.rs), [menu presses](crates/cujuju-ui/tests/overlays/menu.rs) and [segment styles](crates/cujuju-ui/src/controls/tests/simple.rs).
- [x] `tri-state-chip` — cycle, maintain disjoint ordered groups and preserve snapshots. [Model and tests](crates/cujuju-core/src/selection.rs)
- [x] `tri-state-chip` — controlled glyph variant, click and keyboard activation. [Control](crates/cujuju-ui/src/controls/tri_state_chip.rs) and [interaction tests](playground/src/filters.rs)
- [x] `tri-state-chip` — disabled state, custom cycle, label and glyph overrides, accessible state labels and remaining indicators. [Control tests](crates/cujuju-ui/src/controls/tests/simple.rs) and [live variants](playground/src/controls.rs)
- [x] `chip-flyout` — multi and tri-state selection, active chips, stable group ordering, tabs, async search and focus return. [Model](crates/cujuju-core/src/chips.rs), [control](crates/cujuju-ui/src/controls/chip_flyout.rs), [tests](crates/cujuju-ui/src/controls/tests/chips.rs) and [option tests](crates/cujuju-ui/src/controls/tests/options.rs)
- [x] `select-flyout` — trigger and row dimensions, list navigation, typeahead, scrolling, disabled options, selection and focus return. [List model](crates/cujuju-core/src/list.rs), [control](crates/cujuju-ui/src/controls/select_flyout.rs) and [tests](crates/cujuju-ui/src/controls/tests/pickers.rs)
- [x] `editable-list-row` — activate, rename, commit on blur, retry failure, busy handling, confirmation, reorder, leading controls, button hints and menu keys. [Edit model](crates/cujuju-core/src/edit.rs), [control](crates/cujuju-ui/src/controls/editable_list_row.rs), [tests](crates/cujuju-ui/src/controls/tests/editable.rs) and [option tests](crates/cujuju-ui/src/controls/tests/options.rs)
- [x] `editable-list-flyout` — inline add, per-row permissions, selection, rename and delete within nested overlays, preferred side and presses that keep it open. [Control](crates/cujuju-ui/src/controls/editable_list_flyout.rs), [tests](crates/cujuju-ui/src/controls/tests/editable.rs) and [option tests](crates/cujuju-ui/src/controls/tests/options.rs)
- [x] `seg-buttons` — host active styles, group selection, individual actions, disabled states and tooltip host configuration. [Control](crates/cujuju-ui/src/controls/seg_buttons.rs) and [tests](crates/cujuju-ui/src/controls/tests/simple.rs)
- [x] `pill-toggle` — controlled switch, focus, keyboard and disabled state. [Control](crates/cujuju-ui/src/controls/pill_toggle.rs) and [tests](crates/cujuju-ui/src/controls/tests/simple.rs)
- [x] `pill-number-picker` — layouts, pop-out on the side with room, bounds, accelerated repeat, spinbutton semantics and right-to-left navigation. [Model](crates/cujuju-core/src/number.rs), [control](crates/cujuju-ui/src/controls/number_picker.rs), [tests](crates/cujuju-ui/src/controls/tests/number.rs) and [option tests](crates/cujuju-ui/src/controls/tests/options.rs)
- [x] `pill-date-picker` — supplied expiration ladder, days-to-expiration calculation, unknown days, named custom rows, pop-out on the side with room, tooltip and selection. [Date model](crates/cujuju-core/src/date.rs), [control](crates/cujuju-ui/src/controls/date_picker.rs), [tests](crates/cujuju-ui/src/controls/tests/pickers.rs) and [option tests](crates/cujuju-ui/src/controls/tests/options.rs)
- [x] [Pointer hold interruption #92](https://github.com/Cujuju/gpui-toolkit/issues/92). [Keystrokes before completion, fresh presses and keyboard holds](crates/cujuju-ui/src/controls/tests/hold_keys.rs) and [menu cancellation](crates/cujuju-ui/tests/overlays/menu.rs).
- [x] [Menu keyboard behavior #93](https://github.com/Cujuju/gpui-toolkit/issues/93). [First focus and Tab cycling](crates/cujuju-ui/tests/overlays/menu.rs), [controlled selects, pointer hover and keyboard isolation](crates/cujuju-ui/src/controls/tests/pickers.rs).
- [x] [Host buttons, scrollbars and modal frames #83](https://github.com/Cujuju/gpui-toolkit/issues/83). [Activation and standalone radio roles](crates/cujuju-ui/src/controls/tests/simple.rs), [overflow, dragging, focus and dismissal](crates/cujuju-ui/src/controls/tests/host.rs). Open Shortcuts on the Surfaces playground page.
- [x] [Shared controls #84](https://github.com/Cujuju/gpui-toolkit/issues/84). [Shortcut capture, keycaps, checkbox and swatch tests](crates/cujuju-ui/src/controls/tests/preferences.rs). See [Controls](playground/src/controls.rs) and the [title bar drag area](playground/src/surfaces.rs).
- [x] `hold-action` — staged holds, hover triggers, progress indicators, cancellation and click suppression. [Model](crates/cujuju-core/src/hold.rs), [control](crates/cujuju-ui/src/controls/hold_action.rs) and [tests](crates/cujuju-ui/src/controls/tests/hold_action.rs)
- [x] `collapsible` — animated disclosure, forced and manual opening, focus and reduced motion. [Model](crates/cujuju-core/src/collapsible.rs), [control](crates/cujuju-ui/src/controls/collapsible.rs) and [tests](crates/cujuju-ui/src/controls/tests/simple.rs)

A Linux X11 run of the [Controls page](playground/src/controls.rs) covered every control
in both themes and both text directions. It also covered the deletion dialog: Escape,
backdrop presses, focus return and one confirmed deletion.
With the pointer still on a row's delete button, its hint stayed hidden behind the dialog,
whether pending or already visible, and returned on the next hover.
On macOS the workspace tests, demo interactions through GPUI's test platform and captures of the
whole page passed. Nobody has clicked through the page there, since the display was locked.
Tests check which assistive actions each control offers, but GPUI has no way to send one.
The later macOS and Windows runs, and the physical keyboard and screen reader checks still missing,
are in the [parity audit](docs/parity-audit.md).

Differences from the SolidJS packages:

- Read-only, busy, popup and live-region states are visible, but the controls do not report them to assistive technology. Disabled controls are reported as disabled.
- GPUI has no layout direction. Hosts set `TextDirection` and the controls mirror themselves. Dock headers and breadcrumbs follow it too, while rails and columns keep their side.
- Hatching always runs at 45 degrees. Colors change at once instead of fading.
- Hosts supply today's date and store open sections themselves.
- An open chip panel follows its trigger when the page scrolls or resizes. It closes once the trigger is out of view.
- Holds, repeating steps, open panels and delete confirmations end when their control leaves the view or its section starts to close. A panel its owner keeps open is hidden for that time.
- Holding Enter or Space starts a hold on a focused `HoldAction::target`. Releasing the key, moving focus or leaving the window cancels it. X11 does not mark key repeats, so there the root needs `track_held_space`, or a press after an unseen release is ignored once. Hover holds have no key.
- A panel that its owner opens out of view does not take the focus.
- When the owner removes the focused part of an open chip or list panel, the panel keeps the keyboard. The part gets it back if it returns before focus moves, once no newer panel or dialog is open.
- A focused number field that is scrolled out of view still takes keys, as inputs do on the web. A picker without a visible trigger does not, since its list could not be seen.
- Switching windows does not save an open name field. It saves when focus moves within the window.
- Custom leading controls remain tab stops while their row is busy.
- Chip, picker and list panels use the plain glass surface, because their content follows the host theme.
- Deleting a row without a custom confirmation asks in the shared alert dialog.
- GPUI does not report the user's language. Chip labels sort in the root Unicode collation order by default; hosts set `Language` with a BCP 47 tag, as they set `TextDirection`, for language-specific order such as Swedish, and empty or unrecognized tags fall back to the root order.
- GPUI cannot read the text of custom content. Hosts name custom date rows with `row_label`.
- Hosts decide from the position of an outside press, not its element, whether a list panel stays open.
- The menu key and Shift+F10 open a row's menu at its bottom corner. The browser did this for the SolidJS rows.
- Rows reorder by drag or Alt with an arrow key. The SolidJS rows left the gesture to the host.

## [5. Logs and notices](https://github.com/Cujuju/gpui-toolkit/issues/6)

- [x] Variable row estimates, keyed heights across edits and reordering, width and layout invalidation, overscan and end padding. [Geometry](crates/cujuju-core/src/virtual_log/layout.rs) and [measurement before paint](crates/cujuju-ui/src/virtual_log/draw.rs)
- [x] Follow the newest row or pin the reading edge, fall back to a neighbor after deletion, jump, hold, restore signed offsets and release on input. [Log](crates/cujuju-core/src/virtual_log/mod.rs) and [model tests](crates/cujuju-core/tests/virtual_log.rs)
- [x] Coalesce each direction, reject stale loads, consume and refill runway, defer corrections during input and fold them near the newest row. [Paging](crates/cujuju-core/src/virtual_log/paging.rs), [motion](crates/cujuju-core/src/virtual_log/motion.rs) and [100,000-row test](crates/cujuju-core/tests/virtual_log.rs)
- [x] Single Tab stop, arrow navigation, pointer and keyboard row menus, delayed attachments, resize and bidirectional history. [GPUI log](crates/cujuju-ui/src/virtual_log/mod.rs) and [playground with dispatch tests](playground/src/virtual_log.rs)
- [x] Keyed replacement and withdrawal, delivery receipts, timeouts, pause, pin, unpin, eviction, validated actions and close once. [Queue](crates/cujuju-core/src/notices/queue.rs) and [clock tests](crates/cujuju-core/tests/notices.rs)
- [x] Tone, icon and duration overrides, custom head, body and foot, hover tools, danger actions, countdown, exit and reduced motion. [Cards](crates/cujuju-ui/src/notices/cards.rs) and [GPUI tests](crates/cujuju-ui/src/notices/tests.rs)
- [x] Inline and native delivery, six placements and auto, folded tray, top panel, sticky chip, lip, console tail, clear and delivery toggles. [Surfaces](crates/cujuju-ui/src/notices/surface.rs), [transitions](crates/cujuju-ui/src/notices/motion.rs) and [playground](playground/src/notices.rs)
- [x] Lazy open, warm-up, paint acknowledgment, display work area, popup ownership, closure, replay and teardown. [Native windows](crates/cujuju-ui/src/notices/native.rs) and [window tests](crates/cujuju-ui/src/notices/tests.rs)

The macOS playground run held #1000 through attachment growth, opened the menu for #999,
paged to #1149 and followed #2000. Native cards measured 320×127 and 320×155 with an
8 px gap. Expiry reflowed the stack. Retry left the pinned card open. The top panel
settled to a 200×26 chip and reopened on click. Switching delivery off and back on
left the tray empty. Inline and native consoles showed one line per notice.

GPUI delivers scroll deltas including momentum. A fling can exhaust the finite runway
before a slow page arrives. Popups follow painted rectangles, with a single scrolling
window for stacks taller than the work area. The host handles system delivery via
`Event::System`. The demo logs that request. Wayland and unknown Linux backends
use inline or host delivery. The Windows and X11 runs, and the
missing touch and multiple display checks, are in the [parity audit](docs/parity-audit.md).

## [6. Pattern matching](https://github.com/Cujuju/gpui-toolkit/issues/7)

- [x] [Standalone engine](crates/cujuju-patterns/src/lib.rs) — keywords, any/all/none lists, wildcard captures, guided blocks, connections and manual expressions. [Node oracle](crates/cujuju-patterns/tests/oracle.mjs) and [comparison](crates/cujuju-patterns/tests/compatibility.rs) cover 103 saved patterns and 550 checks, including every catalog type, scoped modifiers, Unicode sets, UTF-16 ranges, lookarounds, backreferences, captures, alerts and filters.
- [x] [Guided editing and session tests](crates/cujuju-patterns/tests/workshop.rs) — selections, preserved blocks, grouping, splitting, detection, reordering, validation, independent manual drafts, custom examples, reset and bounded undo.
- [x] [Workshop](crates/cujuju-ui/src/patterns/mod.rs), [controlled builder](crates/cujuju-ui/src/patterns/builder.rs) and [playground](playground/src/patterns.rs) — [GPUI dispatch tests](playground/src/patterns/tests.rs) apply all six presets, test saved values, reopen and cancel, edit lists and captures, split multiline text at UTF-16 offsets, reload cleared filter fields, check host preview and meaning blocking. [Input tests](crates/cujuju-ui/src/input/tests.rs) cover multiline selection and geometry.

Node 26.13 ran the pinned TypeScript engine directly. The comparison checks expression text, flags,
capture keys, raw UTF-16 groups, nonempty highlights, rejection reasons, meaning requests and alerts.
The macOS playground ran with temporary settings. Window-scoped captures confirmed dark and light,
narrow layout, block and regex lanes, fixed footer, alert preview, saved match and editor dialog.
The native flow pairs blocks with syntax in scrollable columns. The host supplies meaning checks
and alert delivery. Matching is synchronous as upstream, so use trusted expressions and bounded input.
Native strings replace isolated surrogate halves for display. Raw groups preserve their code units.
Other platforms, and the physical IME checks still missing, are in the [parity audit](docs/parity-audit.md).

## [7. Desktop infrastructure](https://github.com/Cujuju/gpui-toolkit/issues/8)

- [x] `electron-updates` — stable and nightly channels, signed manifests, missing architectures, malformed feeds and server failures. [Feed](crates/cujuju-updates/src/feed.rs), [manifest](crates/cujuju-updates/src/manifest.rs) and [feed tests](crates/cujuju-updates/src/feed_tests.rs)
- [x] `electron-updates` — content-defined chunks, seeds from the installed app, coalesced ranges, hash checks and rejected traversal. [Index](crates/cujuju-updates/src/index.rs), [sync](crates/cujuju-updates/src/sync.rs), [sync tests](crates/cujuju-updates/src/sync_tests.rs) and [upstream golden files](crates/cujuju-updates/tests/fixtures/upstream)
- [x] `electron-updates` — automatic and manual downloads, scheduled checks after sleep, channel switches mid-operation, two staging slots, a ready update kept through failed refreshes and one-line errors. [Updater](crates/cujuju-updates/src/updater.rs), [schedule](crates/cujuju-updates/src/schedule.rs) and [lifecycle tests](crates/cujuju-updates/src/updater_tests.rs)
- [x] `electron-updates` — staged contents rechecked before each launch, guarded Windows handoff and elevated retry, refusal of translocated, unbundled and unwritable installs, swaps that replace only the app that was running, rollback and relaunch. Bundle versions, executables and identifiers come from the top-level XML or binary plist entries. [Install](crates/cujuju-updates/src/install.rs), [identity](crates/cujuju-updates/src/installed.rs), [swap](crates/cujuju-updates/src/swap.rs), [Windows guard](crates/cujuju-updates/src/windows_guard.rs), [install tests](crates/cujuju-updates/src/install_tests.rs), [swap tests](crates/cujuju-updates/src/swap_tests.rs) and [Windows guard tests](crates/cujuju-updates/src/windows_guard_tests.rs)
- [x] `electron-updates` — key generation, signing, per-OS nightly uploads with the manifest last, retry that skips identical files, uploads that never replace a file even when publishers overlap, one command per output folder, refusal of files repackaged after signing, refused drafts, promotion only after checking the published manifests and indexes as an app would, and dry runs. [Release tool](crates/cujuju-updates/src/release/mod.rs) and [release tests](crates/cujuju-updates/src/release/tests.rs)
- [x] `electron-updates` — packaged Linux Type 2 AppImage update and relaunch, atomic exchange where supported, and journaled recovery from interrupted Unix swaps. [Swap](crates/cujuju-updates/src/swap.rs), [recovery](crates/cujuju-updates/src/recovery.rs) and [recovery tests](crates/cujuju-updates/src/recovery_tests.rs)
- [ ] `electron-updates` — a real UAC prompt, per-machine NSIS updates, Developer ID and notarized Gatekeeper acceptance, and OS-triggered App Translocation.
- [x] `electron-demo-screenshots` — seeded scenes, one launch or one per scheme, readiness and exit reasons, layout settling, growth, restored viewport and cleanup after failure. [Capture](crates/cujuju-capture/src/capture.rs), [stage](crates/cujuju-capture/src/stage.rs) and [pixel tests](crates/cujuju-capture/src/capture_tests.rs)
- [x] `electron-demo-screenshots` — release promotion from an up-to-date main, unchanged images, generated branch, reused pull request and merge fallback. [Promotion](crates/cujuju-capture/src/promote.rs) and [command tests](crates/cujuju-capture/src/promote_tests.rs)
- [x] [Updates page](playground/src/updates.rs) and [capture command](playground/src/capture.rs) — every playground page in both themes. Tests cover recovery from a damaged download, a dry-run install and identical repeat captures.

Update tests use temporary folders and keys made for the test. Most record launches instead of making
them. The swap tests run the real script on disposable apps and passed on macOS and on Linux under
WSL. Nothing was published or installed. Upstream's unmodified Node 24 client found, verified and
rebuilt a macOS and a Windows release made by an earlier build of the Rust tool, fetching 64 KB of a
4 MB app. The wire format is unchanged since. macOS capture used Metal and Linux capture used
software Vulkan.
On Windows the native page rejected a damaged download, recovered and showed its installer command.
Two capture runs in separate processes wrote identical files without showing a window.
Windows 11 runs of the [Windows guard tests](crates/cujuju-updates/src/windows_guard_tests.rs)
exercised the real `SystemLauncher` (`CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`),
`powershell.exe` handoff guard and disposable compiled `.exe` installers on temporary fixtures:
changed installs before shutdown and competing installs during handoff (including replacement
during staged hashing) refused queued older installers, per-user runs updated `App.exe` and
`update-seed.bin` so the next cycle downloaded only changed chunks, simulated 740 retries in
`powershell.exe` rechecked before elevation and exited with code `1223` on simulated UAC
cancellation (leaving the installed app untouched; the detached guard runs after quit so the
updater process does not receive that exit code), and switching from nightly to stable dropped
staged nightlies.

The host supplies HTTPS, so proxies and certificates follow the app. `ShellExecuteEx` (and
`Verb = 'runas'` in the Windows handoff guard) replaces Electron's elevate.exe; on a declined
prompt `ShellExecuteEx` fails with `GetLastError` `1223` (`ERROR_CANCELLED`) and the detached
handoff guard exits with code `1223`.
The swap script takes paths as arguments instead of quoted text, and the Windows guard passes its
paths and digests as base64 JSON inside `-EncodedCommand`.

On Windows the updater records the installed executable and `update-seed.bin` state when it is
created, checks them before launching the handoff guard, and rechecks them together with the
staged installer after the quitting process exits and again before any elevated retry.
On macOS and Linux the updater records the installed app when it is created and holds it open until
the swap ends. An app that was replaced since then stays, even with the same identifier. So does a
bundle whose executable or Info.plist was rewritten. If the running bundle has an identifier, the
update must carry exactly that one, so an app that changes its identifier needs a manual install.
Bundles without one rely on name, executable and version. Where supported (Linux with GNU coreutils
`mv -T --exchange`), the swap helper atomically exchanges the staged app and target with no
missing-app window; otherwise it sets the old app aside in a recorded `<name>.old.*` folder and
writes `pending-swap.json` in the updater directory. `recover_interrupted_swap` restores only the
verified recorded backup via no-overwrite rename (`RENAME_NOREPLACE` / `RENAME_EXCL`), never scans
for arbitrary `.old.*` backups, and preserves existing targets, newer installations and user files.

On Debian (x86_64, FUSE 3), disposable 2.2 MB Type 2 AppImages built with `appimagetool` updated
from 1.0.0 to 1.0.1 over local HTTP (fetching 277 KB of delta chunks), swapped atomically and
relaunched into a fresh FUSE mount with forwarded flags; a `SIGKILL`-interrupted two-rename swap
was recovered via `recover_interrupted_swap` and relaunched v1.0.0 via FUSE.

On Apple Silicon macOS, a [separate probe](https://github.com/Cujuju/gpui-toolkit/issues/39#issuecomment-8094934256)
stopped the swap helper between the two renames. Calling `recover_interrupted_swap` restored the
original ad hoc signed 1.0.0 bundle, and an explicit LaunchServices reopen started it. Automatic
restart after an interrupted swap was not tested.

Known limits: a process running as the user can change files between the last check and the rename or
launch. On filesystems or platforms without atomic exchange, a crash between the two renames leaves
the old app in its recorded `.old.*` folder until `recover_interrupted_swap` runs. On Windows a
competing installer that only writes after the guard's final check and installer launch can still
race the launched installer. Three per-user NSIS 3.11 no-elevation scenarios (plus one fixture
entry, 4/4 in [#119](https://github.com/Cujuju/gpui-toolkit/pull/119) at `abcc501`,
[report](https://github.com/Cujuju/gpui-toolkit/issues/24#issuecomment-8139375585)) verified
`update-seed.bin` and 76.6% delta reuse, relaunch and no-relaunch flows, stale downgrade guards,
and tamper refusal; per-machine NSIS installs, interactive UAC prompts, and Authenticode signing
remain open in [#24](https://github.com/Cujuju/gpui-toolkit/issues/24). On macOS the
helper always starts a new copy, because LaunchServices can still pick the one that just quit. An app
that allows only one copy must check for another when it starts.

GitHub can't lock a release, so promote one version at a time, after its nightlies have finished. Both
commands look at the release again before and after their last write, so an overlap is refused or
reported by at least one of them. A rebuilt file with an uploaded name needs a new version or a manual
delete.

GPUI has no Windows headless renderer, so capture draws with GPUI's D3D11 renderer into a hidden
window.

On a logged-in macOS desktop with Gatekeeper enabled, run the six
[packaged checks](crates/cujuju-updates/tests/macos_packaged.rs) for [#38](https://github.com/Cujuju/gpui-toolkit/issues/38)
with `cargo test --locked -p cujuju-updates --test macos_packaged -- --ignored test_ --nocapture`.
They use disposable bundles, a throwaway release key and local files for GitHub responses.

On macOS 26.6.2 arm64, the updater reused installed chunks, swapped ad hoc signed Mach-O
bundles from 1.0.0 to 1.0.1 and relaunched through LaunchServices with the expected path,
identifier, version and arguments. The helper ran `open -n` after the original process exited.
Strict codesign verification passed. A missing stage
left 1.0.0 in place. A fixture-local `mv` forced the final rename to fail after the original
was set aside. The swap script restored 1.0.0. Both cases relaunched the original signed app.

Checks rejected a modified stage, manual replacement while running, mismatched bundle
version or identifier, wrong signing context and altered manifest version. Unbundled,
unwritable and simulated `/AppTranslocation/` paths were refused. Gatekeeper rejected
the ad hoc bundles (`spctl --assess --type exec` exited 3). The six packaged checks passed
again at `eafac5a` (delta 305,762 / 2,957,070 bytes, `spctl` exit 3, no Developer ID identity).
Developer ID signing, notarized acceptance, actual OS translocation, and per-machine Windows NSIS
and real UAC checks remain open in [#24](https://github.com/Cujuju/gpui-toolkit/issues/24).

## [8. Verification](https://github.com/Cujuju/gpui-toolkit/issues/9)

- [x] Reconcile package exports, tests, design notes and playground cases with this register. [Comparison and differences](docs/parity-audit.md#packages)
- [x] Run the available Windows 11, macOS and Linux checks of input, accessibility, window scaling, motion, high-volume scrolling and multi-window behavior, and record the results. [Evidence matrix](docs/parity-audit.md#evidence-matrix)
- [ ] Check what those machines could not: a physical Windows desktop in [#41](https://github.com/Cujuju/gpui-toolkit/issues/41), and IME, speech, mixed scale and frame times on macOS and Linux in [#72](https://github.com/Cujuju/gpui-toolkit/issues/72).

The [parity audit](docs/parity-audit.md) lists each package, behavior this register does not name,
platform limits and the evidence still missing. Raw touches run through GPUI's recognizer in
[log tests](crates/cujuju-ui/tests/virtual_log.rs). [Platform tests](crates/cujuju-ui/tests/platform.rs)
cover the accessibility tree, five display scales, key release by focus and two independent windows.
Both use GPUI's test platform and do not replace runs on hardware.

## Exclusions

- `capacitor-live-updates` distributes web bundles to a Capacitor runtime. Native desktop binaries use the updater in phase 7.
- DOM listeners, portals, CSS injection, Electron IPC and DevTools capture are platform mechanisms. Their user-visible behavior belongs in the relevant rows above.

## [Shared 3D views](https://github.com/Cujuju/gpui-toolkit/issues/100)

- [x] Optional [three-rs canvas](crates/cujuju-three/src/view.rs) and [playground page](playground/src/three.rs). GPUI [shared textures](https://github.com/Cujuju/gpui/pull/1) and [host canvases](https://github.com/Cujuju/three-rs/pull/51) are pinned in Cargo.
- [x] Windows DX12 resize, clipping, opacity, menu input, idle reuse and device recovery. The [device bridge](crates/cujuju-three/src/device.rs) matches the GPUI adapter and submits the fence signal before publishing.
- [x] Component checks on macOS and Linux. Native shared textures there depend on [#47](https://github.com/Cujuju/gpui-toolkit/issues/47).
- [ ] Meet the [prototype CPU budget](https://github.com/Cujuju/gpui-toolkit/issues/35) during sustained orbit. Tracked in [#104](https://github.com/Cujuju/gpui-toolkit/issues/104).

## [Standalone reorder list and grid](https://github.com/Cujuju/gpui-toolkit/issues/127)

Source [Cujuju/solid-reorder-list](https://github.com/Cujuju/solid-reorder-list/tree/a294e2c4c83a53e409fa7d358f938b007897f010).

- [x] Variable heights and widths, edge overlap, directional hysteresis, gutters, partial rows and wrapped displacement. [Model](crates/cujuju-core/src/reorder.rs) and [tests](crates/cujuju-core/tests/reorder.rs)
- [x] Mouse threshold, touch hold, preview, cancellation, release and Alt+Arrow moves. [View](crates/cujuju-ui/src/reorder.rs), [interaction tests](crates/cujuju-ui/tests/reorder.rs) and [demo](playground/src/reorder.rs)

GPUI uses explicit grid columns and a shadow on the lifted item. Arbitrary GPUI
children lack CSS scale transforms. Nested controls must stop press propagation
to opt out. GPUI claims touch drags at press, so an early flick abandons the
reorder without transferring the gesture to the parent scroll view.
