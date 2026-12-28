# Parity audit

This audit compares the native toolkit with
[solidjs-toolkit at 95b18f5](https://github.com/Cujuju/solidjs-toolkit/tree/95b18f5a13b552f93ab73a9059c32b6c3b9c74cf/packages).
[PORT.md](../PORT.md) records what each phase delivered. This page records what the
register's one-line summaries leave out, and what is still unproven.

**Status: compared, with the differences below.** Every package except `capacitor-live-updates` has a
native counterpart. The combined code passed its automated checks on Windows 11, macOS and Linux.
This is not a claim of full parity: the differences are listed here, and some platform checks could
not be run. Those are tracked in [#41](https://github.com/Cujuju/gpui-toolkit/issues/41) for Windows,
[#72](https://github.com/Cujuju/gpui-toolkit/issues/72) for macOS and Linux, and
[#24](https://github.com/Cujuju/gpui-toolkit/issues/24) for packaged updates.

## Packages

Test counts are upstream declarations, with a parameterized test counted once.
They measure how much behavior there is to compare. They are not a coverage target.
"Test names compared" means each upstream test name was read beside the native tests,
and unclear cases were checked in the code. It does not mean every test was ported.

| Package | Upstream tests | Phase | Compared |
| --- | ---: | ---: | --- |
| accordion-dock | 322 | 3 | Test names and exports compared, differences below |
| tiling-window-manager | 202 | 3 | Test names and exports compared, differences below |
| pill-number-picker | 148 | 4 | Test names and exports compared, differences below |
| hooks | 145 | 1 | Test names and exports compared |
| pill-date-picker | 141 | 4 | Test names and exports compared, differences below |
| kv-tooltip | 124 | 2 | Test names and exports compared, differences below |
| context-menu | 100 | 2 | Test names and exports compared, differences below |
| virtual-log | 70 | 5 | Test names and exports compared |
| electron-updates | 69 | 7 | Test names and exports compared |
| electron-notices | 62 | 5 | Test names and exports compared |
| chip-flyout | 55 | 4 | Test names and exports compared, differences below |
| pill-toggle | 54 | 4 | Test names and exports compared, differences below |
| tri-state-chip | 54 | 4 | Test names and exports compared, differences below |
| anchored-popover | 50 | 2 | Test names and exports compared, differences below |
| editable-list-row | 50 | 4 | Test names and exports compared, differences below |
| hold-action | 40 | 4 | Test names and exports compared, differences below |
| capacitor-live-updates | 37 | — | Excluded in PORT.md |
| seg-buttons | 37 | 4 | Test names and exports compared, differences below |
| editable-list-flyout | 36 | 4 | Test names and exports compared, differences below |
| pattern-workshop | 34 | 6 | Test names and exports compared |
| collapsible | 32 | 4 | Test names and exports compared, differences below |
| glass | 28 | 2 | Test names and exports compared, differences below |
| select-flyout | 28 | 4 | Test names and exports compared, differences below |
| glass-menu | 25 | 2 | Test names and exports compared, differences below |
| alert-dialog | 23 | 2 | Test names and exports compared, differences below |
| electron-demo-screenshots | 10 | 7 | Test names and exports compared |

Three more sources were compared:

- **Browser tests:** each test in upstream's `playground/e2e` was matched by name with a native test,
  apart from its CSS packaging and page coverage checks, which apply only to the web. One case was
  missing. A `KvTooltip` stayed visible over a popover opened from code or the keyboard. It now hides,
  and [tooltip tests](../crates/cujuju-ui/tests/overlays/tooltip.rs) cover it.
- **Demo pages:** the native playground groups upstream's pages. Some options have tests but no live
  demo, including the dock's open limit and rail divider, the tooltip's delays, and the control
  options tracked in [#73](https://github.com/Cujuju/gpui-toolkit/issues/73), which are now covered by
  [control option tests](../crates/cujuju-ui/src/controls/tests/control_options.rs) and
  [hold indicator angle tests](../crates/cujuju-ui/src/controls/hold_action.rs).
- **Dock design notes:** the notes on state, order, sizing, resizing, leaves, breadcrumbs, panels,
  flyouts, motion, the rail and tear-off were read beside the native code and tests. No further gap
  was found. The notes on CSS rules, flyout rendering and upstream's own tests were not read.

## Behavior the register does not name

The register's summaries leave these out. All were found in the native code, and most have a test of
their own. [Control tests](../crates/cujuju-ui/src/controls/tests) and
[overlay tests](../crates/cujuju-ui/tests/overlays) are grouped by area.

- **pill-toggle:** mixed, loading and read-only states, the eye variant, Enter does nothing, held Space acts once.
- **pill-number-picker:** precision, excluded zero, commit rules, inline editor, segments, collapse.
- **pill-date-picker:** color ramp, row states, custom rows, pop-out, unknown days.
- **seg-buttons:** radio group roving with wrap, skipped disabled items, right-to-left, stable bold width.
- **collapsible:** persistence through the host, lazy content, unmount on close, inert closed content.
- **hold-action:** shapes, placement, direction, a second pointer.
- **chip-flyout:** selected items hoisted once per opening, Clear, badges.
- **editable-list-row:** deferred rename, focus return.
- **kv-tooltip:** hide on scroll, suppression after a press, one tooltip at a time.

## Overlay and control differences

[PORT.md](../PORT.md) lists the intended differences of phases 2 and 4. An early comparison of phase 4
listed more gaps: button hints, the row menu keys, list placement and press handling, the "Confirm"
hint, changed field names, unknown days, custom row names, pop-out gaps and label order.
[Option tests](../crates/cujuju-ui/src/controls/tests/options.rs) and
[chip tests](../crates/cujuju-ui/src/controls/tests/chips.rs) now cover each one. Label order follows the
`Language` the host sets ([#55](https://github.com/Cujuju/gpui-toolkit/issues/55)).

Reading the code also showed these differences:

- **kv-tooltip:** pointer offset, hysteresis, edge distance, gap and panel width are fixed. A plain trigger
  is a tab stop only with `.focusable()`, names its trigger section with `.aria_label(...)`, and puts its
  description on the `Role::Section` wrapper around it ([#58](https://github.com/Cujuju/gpui-toolkit/issues/58)).
  The floating panel omits a duplicate `Role::Tooltip` label while keeping interactive `extra` descendants
  accessible; arbitrary wrapped control limits remain in [#58](https://github.com/Cujuju/gpui-toolkit/issues/58).
- **kv-tooltip, host-controlled panel:** `KvTooltipPanel` holds rows only. Upstream's also takes extra or
  interactive content, a status role and its own label, and tells the host when the browser dismisses
  it. The native panel stays until its host stops rendering it, also when a popover opens.
- **alert-dialog, context-menu:** titles, descriptions, labels and buttons are text. A menu can hold
  custom rows.
- **anchored-popover:** GPUI cannot link a trigger to its panel for screen readers.
- **glass-menu:** the shell takes no role or label. The popover around it does.
- **glass:** presets, ranges and saved JSON match. GPUI cannot apply the backdrop saturation and blur
  values, so they are saved without a slider.
- **hold-action:** the indicator takes one border width, not one per side. The host applies any easing to the
  progress it passes.

[Overlay tests](../crates/cujuju-ui/tests/overlays/upstream.rs) add direct checks of upstream cases:
closing submenus when a menu moves, fractional slider steps, touch on neighboring submenus,
centered and side placement, custom margins and hide delays, and where a tooltip stays as focus
or the window changes.

Rechecked on the combined code:

- **Held keys and touches at a dialog** ([#57](https://github.com/Cujuju/gpui-toolkit/issues/57),
  [#52](https://github.com/Cujuju/gpui-toolkit/issues/52)): [key](../crates/cujuju-ui/tests/overlays/keys.rs),
  [touch](../crates/cujuju-ui/tests/overlays/touch.rs) and
  [window](../crates/cujuju-ui/tests/overlays/windows.rs) tests pass.
- **Hidden dialogs** ([#36](https://github.com/Cujuju/gpui-toolkit/issues/36)) and **native hints beneath
  dialogs** ([#25](https://github.com/Cujuju/gpui-toolkit/issues/25)), including the pattern workshop:
  [hidden](../crates/cujuju-ui/tests/overlays/hidden.rs) and
  [hint](../crates/cujuju-ui/tests/overlays/hint.rs) tests pass.
- **Focus when overlapping panels return** ([#60](https://github.com/Cujuju/gpui-toolkit/issues/60)):
  [focus tests](../crates/cujuju-ui/src/controls/tests/focus.rs) pass.
- **Dialogs over docks, drags and Space panning:**
  [dock overlay tests](../crates/cujuju-ui/tests/overlays/dock.rs) pass.

One limit remains. Hover on a page element can stick beneath a dialog after a lost mouse release
([#61](https://github.com/Cujuju/gpui-toolkit/issues/61)). Hosts that capture keys must check both
`AlertDialog::is_shown` and `Window::default_prevented`.

## Other differences

- **Focus and scrolling** ([#67](https://github.com/Cujuju/gpui-toolkit/issues/67)): GPUI 0.3.0 does
  not scroll a focused element into view on its own. Scrolling areas now opt in via `follow_focus`
  and focusable controls via `reveal_on_focus`, scrolling keyboard-focused controls into view across
  single and nested areas while leaving pointer interactions alone. The playground sidebar rail,
  pages, clipped list, and `cujuju-ui` controls use it, and the 10 tooltip rows in the Surfaces
  clipped list are tab stops whose `hide_on_scroll` and frozen anchors settle after focus scrolling.
  [Hook](../crates/cujuju-ui/src/hooks/tests.rs),
  [tooltip](../crates/cujuju-ui/tests/overlays/tooltip.rs),
  [Surfaces](../playground/src/surfaces.rs), and
  [playground](../playground/src/main.rs) tests cover Tab and Shift+Tab in a 500-pixel-tall window,
  backed by [native macOS verification](https://github.com/Cujuju/gpui-toolkit/issues/67#issuecomment-8107821352).
  Plain tooltip triggers are now named with `.aria_label(...)`; remaining `AnyElement`
  trigger-contract and screen-reader speech limits stay tracked in
  [#58](https://github.com/Cujuju/gpui-toolkit/issues/58).
- **accordion-dock, content and events:** panel titles, rail labels and the breadcrumb separator are
  text, where upstream takes elements. `render_crumb` covers crumbs. A panel sets an accent, not its own
  classes. `detach` returns nothing, and a failure arrives as `DetachFailed`. The host saves the layout.
- **tiling-window-manager:** `TabStrip` cannot wrap a tab, set attributes on one, name its list or
  replace the overflow button. Tab labels and the icons of center actions are text.
- **accordion-dock, reading direction:** breadcrumbs, headers, their buttons and indents follow the
  host's `TextDirection`, and Left and Right move the way they point. Rails and columns keep their
  side. The default breadcrumb arrow follows it, and a host's own
  separator is drawn as given
  ([#18](https://github.com/Cujuju/gpui-toolkit/issues/18)).
  [Tests](../crates/cujuju-ui/tests/dock_direction.rs) cover both directions.
- **accordion-dock, rail tab to panel:** upstream links each rail tab to the panel it controls.
  Both native names start with the panel's title, and the tab adds any count, badge or pin. The
  tab reports whether it is selected, but nothing links the two.
  [Dock tests](../crates/cujuju-ui/tests/dock_view.rs) check open and closed tabs against their
  panels. GPUI 0.3.0 keeps element node ids private. A parent can
  read its children's ids once they are laid out, which is after the rail before them. Laying
  the columns out first would also put them before the rail in reading order. Using the
  previous frame's id is unsafe, because AccessKit panics when a linked node is missing.
  Tracked in [#19](https://github.com/Cujuju/gpui-toolkit/issues/19).
- **accordion-dock, Space to pan:** the window root must be wrapped in `track_held_space`,
  and something in the window must have keyboard focus.
  [The focus-path test](../crates/cujuju-ui/tests/platform.rs) shows which elements see
  the press and release.
- **Touch drags:** tiles, dock splitters and rails follow the mouse only.
  [Tile](../crates/cujuju-ui/tests/tiling_view.rs) and [dock](../crates/cujuju-ui/tests/dock_view.rs)
  tests confirm that a finished touch leaves later mouse drags and clicks alone. A tap made
  while the mouse drags a splitter ends that drag. Tracked in
  [#12](https://github.com/Cujuju/gpui-toolkit/issues/12).
- **electron-updates, index building:** upstream exports `buildIndex` for custom release scripts.
  The native release tool builds indexes itself and keeps that function private.
- **electron-updates, packaged installs:** ad hoc signed macOS bundles updated, rolled back and
  relaunched. Linux AppImages updated and relaunched. On both, an explicit recovery call restored
  the original app after an interrupted swap, and it opened again. On Windows 11, three per-user
  NSIS 3.11 no-elevation scenarios (plus one fixture entry, 4/4 in
  [#119](https://github.com/Cujuju/gpui-toolkit/pull/119) at `abcc501`,
  [report](https://github.com/Cujuju/gpui-toolkit/issues/24#issuecomment-8139375585)) verified
  `update-seed.bin` and 76.6% delta reuse, relaunch and no-relaunch flows, stale downgrade guards,
  and tamper refusal.
  [PORT.md](../PORT.md) lists what those runs covered. Still unproven are automatic restart after
  an interrupted swap on macOS, Developer ID and notarized acceptance, real App Translocation, and
  per-machine NSIS / real UAC prompts and Authenticode signing. Tracked in
  [#24](https://github.com/Cujuju/gpui-toolkit/issues/24).
- **electron-updates, Windows handoff:** a guard now refuses a staged installer when the installed
  app changed before or during shutdown, and checks again before asking for elevation
  ([#37](https://github.com/Cujuju/gpui-toolkit/issues/37)). Windows 11 tests ran the real launcher
  and PowerShell guard with small stand-in installers and a simulated elevation failure. An
  installer that starts writing after the guard's last check can still race it.
- **electron-demo-screenshots, page growth:** upstream finds hidden content in the DOM. A native
  demo reports it through `Demo::overflow`, which defaults to none. DevTools helpers have no
  native use.
- **pattern-workshop, host duties:** as upstream, the host answers meaning checks and delivers
  alerts. Matching blocks its thread, so use trusted expressions and bounded text.

Phase 3 ran its page on Windows with isolated settings. [PORT.md](../PORT.md) lists what
that run covered. It does not replace the final run below.

## Defects found and fixed

Each case failed on 5055808 before the fix.

- **[Log stays in scrolling mode after touch (#14)](https://github.com/Cujuju/gpui-toolkit/issues/14).**
  The log treated GPUI's touch-drag offer as contact. An unclaimed pan never ends that
  offer, and a touch cancelled before it pans reports nothing. Contact now starts and
  ends with the recognized pan. [Raw touch tests](../crates/cujuju-ui/tests/virtual_log.rs)
  cover taps, long presses, still lifts, cancellation, caught momentum and child gestures.
- **[Notice exits ignore live motion changes (#15)](https://github.com/Cujuju/gpui-toolkit/issues/15).**
  The app preference was copied into the notice configuration. The queue now reads the
  current preference, and the configuration holds only an explicit request.
  [Notice tests](../crates/cujuju-ui/src/notices/tests.rs) switch the preference both ways.
- **A key press resumed a paused notice.** GPUI drops hover on keyboard input by default,
  so a notice could expire under a still pointer. The notice panel now reads the hit test.

Review of those fixes found four more, each reproduced by a test before its fix:

- **A log hidden or removed during a pan stayed in scrolling mode.** It never saw the release. It
  now lets go when its window stops painting it. Moving it to another parent keeps the pan.
- **Mouse and touch released each other.** A stray mouse move ended another log's pan. Each log
  now tracks the two separately.
- **A notice stayed paused after the pointer left its window.** GPUI keeps the last position, so
  the next frame hovered the notice again. On Windows no exit event arrives, and the notice
  relies on GPUI reporting which window is hovered. That path has no automated test.
- **Turning on reduced motion during a fade showed the card at full opacity until its deadline.**
  The preference change alone now ends the fade, and the Top style's resize.

A second review found more, also reproduced first:

- **Notices stayed paused after the window under the pointer closed.**
- **Notices ran out under the pointer** when they opened from an empty Top panel, or when native
  delivery was turned off while already inline. Hover alone now decides whether they pause.
- **A pointer that left while no notice was shown still paused the next one.**
- **A panel with the id `hidden` clashed with the breadcrumb ellipsis.** GPUI drops one of two
  accessibility nodes that share an id, and stops debug builds.

A third review found four more:

- **A row that captured the release kept the log in scrolling mode.** The log now listens first.
- **A tap, or another mouse button, released a mouse held on a log.**
- **Notices stayed paused after the notice center was removed under the pointer.** An inline
  center that returns now waits for the pointer to move, or for GPUI to report the window hovered.
- **On Windows, a pointer that left before the first notice still paused it.** A unit test covers
  the decision. The Windows hover report itself has no automated test.

A fourth review found two more:

- **A tap whose release a row captured left another log's mouse contact held.**
- **Notices stayed paused after a hovered custom card stopped rendering.**

A fifth and sixth review found two more. They also found an older defect: a custom card that stopped
rendering kept its native space ([#44](https://github.com/Cujuju/gpui-toolkit/issues/44)). That was
fixed separately in [#53](https://github.com/Cujuju/gpui-toolkit/pull/53):

- **A tap whose press a row captured released a mouse held on another log.** Logs in a
  window now share the tap mark.
- **A release or pan end that one log's row captured left another log in scrolling mode.** The
  first log to hear it now tells every held log in the window.

A seventh review found two more:

- **A log held or still scrolling while it moved to another window stayed in scrolling mode.** Each
  window now has its own contact, which ends when that window stops painting the log.
- **A notice under an overlay that blocks the mouse but not scrolling stayed paused.**

An eighth review found one more. It also found gaps in the fix for moved logs:

- **On X11, a notice under a still pointer kept running after a window over it went away.** GPUI's
  report that the window is hovered now counts as a return. A unit test covers the decision.
  X11 itself was not run. GPUI's position is out of date if the pointer moved in the other window,
  so the notice can pause or run wrongly until the next move.

A ninth review found two more:

- **A scrolling log shown in two windows stalled when one was minimized.** The other window now
  runs its frames.
- **A file dragged across a notice left it paused.** Notices now ignore the pointer during a drag,
  as upstream's hover events do.

A tenth review found three more:

- **A second window that showed a scrolling log while hidden stalled it in the visible one.** Hidden
  windows no longer take over the log's frames.
- **A file dropped on a notice let it run out under a still pointer.** On Windows and Linux the
  platform's hover report can still delay the pause until the next move.
- **A row dragged out of the app left the log held.** The log now also listens for the end of a
  drag the platform took over. A simulated event covers it. No real drag was run.

An eleventh review found two more:

- **A notice stayed paused after its hovered window was hidden**, even when another window also
  showed it. Hiding a window now ends its hover. The pause returns on the next move or hover report.
- **A tap no longer let go of a row the log was holding in place.** It does again, without
  affecting a held mouse.

Combining these fixes with [#53](https://github.com/Cujuju/gpui-toolkit/pull/53) needed one change.
An empty card no longer leaves a panel behind, so nothing reported that the pointer had left it.
The notice center now ends that hover itself. It pauses again when the card returns under a still
pointer.

Review of the combined code found two more defects, which came from #53:

- **A card stayed closed when its data returned while its popup was closing
  ([#56](https://github.com/Cujuju/gpui-toolkit/issues/56)).** GPUI merged the two updates into
  one, and the center ignored it. Tests cover new and delivered notices, `notify` and `refresh`,
  and a closing stack.
- **Popups could close and reopen without end.** This happened when a custom card switched between
  content and nothing on every render, because the center's own hover and size updates checked
  closed cards again. Now only host and queue changes do, and `warm` after windows were lost.

One limit remains. A popup takes its height from the content, so content that reads the window's
height, or changes its own on every render, can resize the popup without end. `Parts` documents
this.

These limits remain in the log:

- **Two mouse buttons at once:** on Wayland, GPUI forgets that the left button is down once another
  button is released, so the next move ends the mouse's hold.
  [A Wayland run](https://github.com/Cujuju/gpui-toolkit/issues/49#issuecomment-8107660436) with a
  virtual pointer reproduced this at 170f269. No physical mouse was used. On Windows, GPUI stops following the
  mouse outside the window at the same point. A left release outside is then missed, and the log
  stays held until the pointer returns or the window loses focus.
- **Control on macOS:** GPUI reports a left release as a right one while Control is down, and hides
  that Control was down. If Control was pressed after the button, the log stays held until the
  mouse moves. [A macOS run](https://github.com/Cujuju/gpui-toolkit/issues/49#issuecomment-8093449444)
  with synthetic AppKit events reproduced this, without a physical mouse. The Windows
  two-button limit comes from reading the source. All are tracked in
  [#49](https://github.com/Cujuju/gpui-toolkit/issues/49).
- **Older Wayland compositors** do not report hidden windows. A scrolling log shown in two windows
  can then stall when one is hidden, until it is used again.
- **Elements painted before every log** can capture these events first. If one hides only a tap's
  press, the tap's release ends the mouse's hold. If it hides a real release, the log stays held
  until a log hears a later end: a mouse move with no button pressed, or another pan's end. The
  hold also ends when the window loses focus or stops showing the log.

The dock audit found these:

- **The current breadcrumb was not marked ([#19](https://github.com/Cujuju/gpui-toolkit/issues/19)).**
  The path is now a named navigation landmark, its ellipsis reports that it is collapsed, and
  its last entry is plain text marked as the current page.
- **Two dock buttons had no accessible name:** a column's title button, and the link that
  returns a panel from its own window. GPUI does not name a button from its text. Fixed in
  [#43](https://github.com/Cujuju/gpui-toolkit/pull/43).

The review of the integrated code, and a UI Automation client on Windows 11, found these:

- **Buttons marked as selected had no action on Windows.** AccessKit offers neither an invoke nor a
  selection action for them. This covered the playground's page list and the pattern workshop buttons
  that share one helper.
  The page list now marks the current page. Workshop buttons with a state now report whether they
  are pressed, as upstream does, and the others report no state.
- **Five playground headings and three text fields had no accessible name.** A
  [playground test](../playground/src/main.rs) now checks names and button states on every page as it opens, and
  [another](../playground/src/workspace/tests.rs) checks an open dock panel.
- **The default breadcrumb arrow pointed backward in right-to-left layouts.**
- **Disabled controls reported themselves as enabled.** macOS showed it on three samples. Fixed in
  [#68](https://github.com/Cujuju/gpui-toolkit/pull/68), and here for pattern workshop buttons.
- **The Glass window had no keyboard access.** Fixed in [#70](https://github.com/Cujuju/gpui-toolkit/pull/70).
- **A new macOS window did not report which control had focus.** Fixed in [#71](https://github.com/Cujuju/gpui-toolkit/pull/71).

[Accessibility tests](../crates/cujuju-ui/tests/dock_accessibility.rs) read GPUI's tree, which
omits the current-page mark. A UI Automation client on Windows 11 read `current=page` from the
last breadcrumb of a running window, and from the new last one after the path was shortened.
Follow-up runs at `eafac5a` attached live Narrator on Windows 10, VoiceOver on macOS (where
Caption Panel OCR confirmed initial window and control speech), and Orca 48.1 +
`speech-dispatcher 0.12.0` on Debian 13 X11 (which confirmed duplicate tooltip speech on all 13
`Surfaces` tooltip triggers at `eafac5a`, reproduced at `e474829` and fixed for
[#58](https://github.com/Cujuju/gpui-toolkit/issues/58) by using `Role::Section` on the trigger
and omitting the duplicate `Role::Tooltip` label on `KvTooltip`'s floating panel; verified 13/13
single-description SSIP `SPEAK` output in Orca 48.1, with arbitrary wrapped control limits still
open in [#58](https://github.com/Cujuju/gpui-toolkit/issues/58)). A [#116](https://github.com/Cujuju/gpui-toolkit/issues/116#issuecomment-8139375329)
recheck on `e474829` showed the `eafac5a` Windows 10 inline notice `Pin` offset was the transient
`250 ms` slide-in entrance animation (settled bounds are inside `ClientToScreenRect` at 100% and 150%
DPI), and [#120](https://github.com/Cujuju/gpui-toolkit/pull/120) (`d721642`) fixed the unnamed
dock counter `div` and verified it via live UIA.

## Platform limits

Source findings come from reading GPUI 0.3.0 and its platform crates. They have not
been observed on hardware.

| Area | Finding | Basis |
| --- | --- | --- |
| Touch | No touch events found in the Windows, macOS or Linux backends. Tests use GPUI's own dispatch. Tracked in [#12](https://github.com/Cujuju/gpui-toolkit/issues/12). | Source |
| Reduced motion | Apps can set `App::set_reduce_motion`, and components honor it. No backend was found that reads the OS preference. | Tests for the app setting, source for the OS |
| Window blur | An app can ask for the desktop behind a window to be blurred on Windows, macOS and some Wayland compositors. GPUI does not report whether it happened. The toolkit asks only on Windows and macOS, and always uses the opaque fallback on Linux. | Source |
| Current page | AccessKit's Windows adapter reports it. The macOS and Linux ones do not. | Windows, macOS and Linux runs |
| Mixed checkboxes | AccessKit's macOS adapter reports every state but off as checked, so a mixed box reads as checked. | macOS run, source |
| Element blur | No API was found to blur content inside a window, so in-window panels need an opaque or tinted fallback. | Source |
| X11 work area | GPUI returns the full display, so automatic notice placement cannot avoid panels and uses the bottom right. | Source |
| Wayland notices | Inline or host delivery. No overlay window. | [PORT.md](../PORT.md) |

## Evidence matrix

Results name the revision they ran on; `e474829` updated pinned GPUI for shared textures, so
earlier desktop runs remain tagged with their exact SHA. 9ca2ee0 has the same code as 9aeecd0.
7636b6e hides a tooltip once a newer popover or menu is on screen. 3e244fa and 50daec1 corrected
when that applies. The macOS runs used an Apple M4 Max on macOS 26.6.2 with one 2× display,
synthetic input, and at `eafac5a` temporary built-in Japanese Romaji IME and VoiceOver runs with
verified restoration of U.S. input and VoiceOver off. The Linux runs used Debian 13 with software
rendering, virtual X11 and Wayland displays, and synthetic input. The Windows 11 session was remote
and locked, with a software display adapter. The Windows 10 runs used a physical Windows 10 Pro
(Build 19045) desktop with an NVIDIA GeForce RTX 3090, three displays at 100%, 150% and 100%,
isolated settings, and at `eafac5a` injected OS cursor movement (`SendInput`/`SetCursorPos`),
temporary Microsoft Japanese IME (`ja-JP`, restored to `en-US`), and live Narrator attachment
(restored off); physical-mouse input, audible Narrator speech verification, and physical touch
remain open in [#41](https://github.com/Cujuju/gpui-toolkit/issues/41) (while the two `eafac5a`
UIA notes were resolved in [#116](https://github.com/Cujuju/gpui-toolkit/issues/116#issuecomment-8139375329)
/ [#120](https://github.com/Cujuju/gpui-toolkit/pull/120)).

| Check | Windows 11 | Windows 10 | macOS | Linux |
| --- | --- | --- | --- | --- |
| Format, build, tests, Clippy | Passed at 50daec1: 1,001 tests | Passed at 7c88194 (`rustc 1.100.1`): 1,015 tests (2 doctests ignored), strict Clippy (`--all-targets --all-features`). `playground` built cleanly at `eafac5a` | Workspace tests and strict Clippy passed at `e474829`: 1,103 passed, 0 failed, 9 ignored, `--all-targets --all-features -- -D warnings`. At `eafac5a`: 1,103 passed, 0 failed, 9 ignored, plus 6/6 `macos_packaged` checks. Earlier: 1,008 tests + 6 packaged checks at 7636b6e; 648 `cujuju-ui` tests + Clippy at 50daec1 | Passed at 9ca2ee0: 1,008 tests. The `cujuju-ui` tests, 649, and its Clippy passed again at 50daec1 |
| Accessible names, roles and focus | A UI Automation client opened and read all ten pages at 4fc5726, and the pattern workshop again at 9aeecd0 (plain tooltip triggers had a description but no name at 4fc5726). After naming plain triggers ([#58](https://github.com/Cujuju/gpui-toolkit/issues/58)), an isolated UIA client confirmed all 13 Surfaces tooltip trigger groups expose both name and full description | A UI Automation client opened all ten pages at 7c88194 (0 unnamed buttons), confirmed disabled states on Pattern workshop and Controls, and confirmed all 13 Surfaces tooltip trigger groups expose visible names. In [#116](https://github.com/Cujuju/gpui-toolkit/issues/116#issuecomment-8139375329) (`e474829`), the `eafac5a` notice `Pin` offset proved to be the `250 ms` slide-in animation (settled bounds inside `ClientToScreenRect` at 100%/150% DPI), and [#120](https://github.com/Cujuju/gpui-toolkit/pull/120) (`d721642`) fixed and UIA-verified the dock counter button role/name | All ten pages reached by keyboard at 951be47, and opened by accessibility action at 170f269 and `eafac5a`. Pressed states and focus in new windows read correctly at 9ca2ee0, and disabled states at 170f269 (plain tooltip triggers had no name then). A [combined macOS integration precheck](https://github.com/Cujuju/gpui-toolkit/issues/58#issuecomment-8108484213) confirmed all 13 Surfaces triggers expose title and help text in one stop per direction; at `eafac5a` under live VoiceOver the 3 sample triggers exposed `AXHelp` | Names, roles, page headings, tabs and dialogs read from the accessibility tree on X11 and Wayland, at 951be47 and 170f269. Tab reached the three plain tooltip triggers, which had a description but no name at those revisions |
| Spoken output, including tooltips ([#58](https://github.com/Cujuju/gpui-toolkit/issues/58)) | Not run | Partial at `eafac5a`: live Narrator attached and stayed stable across controls and Notices, then restored (`RunningState=0`); audible speech remains unverified programmatically (no UIA text transcript without audio capture) | Partial at `eafac5a`: live VoiceOver attached across all 10 pages, and exact-window Caption Panel OCR confirmed initial window/control speech (`Cujuju GPUI Playground, window, Foundation, button, has keyboard focus`) and button hint, then VoiceOver was restored off via System Settings (`voiceOverOnOffKey=0`, `isVoiceOverEnabled=false`). Per-page VoiceOver cursor traversal and `#58` tooltip double-speech remain open | Partial / defect confirmed at `eafac5a` ([Debian X11 report](https://github.com/Cujuju/gpui-toolkit/issues/72#issuecomment-8139115889)): Orca 48.1 + `speech-dispatcher 0.12.0` (`sd_capture` SSIP `SPEAK`, no `/dev/snd` audio) spoke controls across playground pages and confirmed duplicate tooltip speech on all 13 `Surfaces` triggers (historical `eafac5a` result; tracked in [#58](https://github.com/Cujuju/gpui-toolkit/issues/58)) |
| IME composition and candidate window | Needs a second input language | Passed for composition/conversion at `eafac5a` with temporary Microsoft Japanese IME (`ja-JP`, restored to `en-US`): Hiragana preedit (`かんじ`), Space candidate conversion (`感じ`), Enter commit, and Escape preedit cancel preserving committed text; candidate window geometry was not measured | Passed at `eafac5a` with temporary built-in Japanese Romaji IME (`Kotoeri`, restored to `U.S.`): single-line and multiline preedit (`is_composing()` deferred `note.json`), native candidate window anchored below caret (`(798,541)` and `(789,705)`, 164 pt vertical step), and Return commit including surrogate-pair `"🇯🇵"`; supplemented by U.S. dead-key preedit, commit and Escape cancel | Partial at `eafac5a` ([Debian X11 report](https://github.com/Cujuju/gpui-toolkit/issues/72#issuecomment-8139115889)): X11 `fcitx5` + `anthy` (`ja`) committed `"edit me\n漢字"` to `Saved note`, but XIM placed the candidate popup at `(135,511)` (~250 px left of caret) and showed preedit only in the popup; headless Sway `zwp_text_input_v3` stayed inactive and user-local `ibus-x11` aborted. Follow-up in [#117](https://github.com/Cujuju/gpui-toolkit/issues/117) fixed `TextInput` to call `window.invalidate_character_coordinates()` when focused caret/marked bounds change (steady-state X11 `fcitx5` + `anthy` now anchors below the caret at `(393,286)` in `Debounced input` and `(384,470)` in `Saved note` line 2, with inline underlined preedit when Fcitx5 XIM `UseOnTheSpot=True`; Fcitx5 default `UseOnTheSpot=False` omits `XIMPreeditCallbacks`, and GPUI `6217a81` X11 XIM style negotiation / cold-start async XIM connect remain upstream) |
| Window blur over a patterned test window | Not visible over remote desktop | Passed at 7c88194 over a 24 px checkerboard pattern (`SetWindowCompositionAttribute` on Windows 10 Build 19045, distinct from Windows 11 Mica), and opaque with blur off | Passed at 951be47, and opaque with blur off | Not available on the compositors used. The opaque fallback passed at 951be47 |
| Mixed scale and moving between displays | Needs a second display | Passed at 7c88194 across three physical displays (`2560×1440` at 100%, `2160×3840` at 150%, `1440×2560` at 100%); anchored and nested popovers aligned and closed in order at 100% and 150% | Needs a second display | Virtual Wayland outputs only, at 951be47: scales 1, 1.5 and 2, and a move between 1 and 2 |
| 100,000-row scrolling, frame times | Remote display only | Debug build at 7c88194 (RTX 3090 D3D11, 750×600 at 100%): median 10.37 ms, p95 14.44 ms, maximum 251.56 ms across 181 render intervals, with 6 synchronous `replace()` calls (211.17–239.41 ms), 0 px anchor drift | Debug build at 951be47: median 8.33 ms, p95 10.83 ms, maximum 66.66 ms between renders | [Debug build at 7636b6e](https://github.com/Cujuju/gpui-toolkit/issues/72#issuecomment-8108554709) with software rendering: median 32 ms between renders on X11, and 45.76 ms on Wayland in a larger window. A 2,000-row log scrolled and followed new rows, on X11 at 951be47 and 170f269 and on Wayland at 951be47 |
| Two windows, Escape and focus isolation | Automated tests only | At 7c88194: detached two dock panels, closed one by title bar, redocked the other, verified independent Escape across two windows, and quit cleanly with one detached. At `eafac5a`: keyboard focus isolation passed across `Properties`, `Solution Explorer`, and the main window (`Tab`, `Shift+Tab`, and `Escape` stayed within the active HWND) | Passed at 951be47 | Detaching two panels, closing one, redocking the other and quitting with one detached passed on X11 at 170f269 and on Wayland at 951be47 and 170f269. Escape isolation was checked on X11 only |
| Notice pause as the pointer leaves | Not run | Control expiry passed at 7c88194 (inline 6,211 ms, native popup 6,218 ms). At `eafac5a`, checks 1–4 passed with injected OS cursor movement (`SendInput`/`SetCursorPos`): inline Tray held >10.1 s and expired 5,629 ms after exit (plus sweep-out + `Enter` normal expiry and re-enter pause/leave resume); native popup held >10.1 s and expired 5,153 ms after exit. Physical-mouse input remains untested | [Passed inline at 7636b6e](https://github.com/Cujuju/gpui-toolkit/issues/72#issuecomment-8108737847): no expiry in pauses longer than the timeout, and the remaining time was kept. Expiry came 167 to 171 ms after that time ran out. In a native popup, only expiry without hover was checked | Passed inline on X11 and Wayland, and in X11 popups, at 951be47 and 170f269. Wayland has no popups |
| Physical touch | No digitizer | No digitizer | Not applicable | No digitizer |

The Windows 10 details are in [the Windows 10 report at 7c88194](https://github.com/Cujuju/gpui-toolkit/issues/41#issuecomment-8114396918),
[the follow-up at eafac5a](https://github.com/Cujuju/gpui-toolkit/issues/41#issuecomment-8138877579),
and [the #116 UIA verification](https://github.com/Cujuju/gpui-toolkit/issues/116#issuecomment-8139375329)
([#120](https://github.com/Cujuju/gpui-toolkit/pull/120) at `d721642`).

The macOS details are in the run reports for [951be47](https://github.com/Cujuju/gpui-toolkit/issues/9#issuecomment-8106957521),
[170f269](https://github.com/Cujuju/gpui-toolkit/issues/9#issuecomment-8107432096),
[9ca2ee0](https://github.com/Cujuju/gpui-toolkit/issues/9#issuecomment-8107577309),
[7636b6e](https://github.com/Cujuju/gpui-toolkit/issues/9#issuecomment-8108323546) and
[50daec1](https://github.com/Cujuju/gpui-toolkit/issues/9#issuecomment-8109106700),
[the two-window check](https://github.com/Cujuju/gpui-toolkit/issues/9#issuecomment-8107033886),
[the wrapped-button check](https://github.com/Cujuju/gpui-toolkit/issues/58#issuecomment-8107016566),
and the `eafac5a` [#72 IME and VoiceOver report](https://github.com/Cujuju/gpui-toolkit/issues/72#issuecomment-8138972070),
[VoiceOver restoration confirmation](https://github.com/Cujuju/gpui-toolkit/issues/72#issuecomment-8138991238),
and [Caption Panel OCR follow-up](https://github.com/Cujuju/gpui-toolkit/issues/72#issuecomment-8139061874).
Frame times there are intervals between render callbacks, not GPU timings.

The Linux details are in [the Debian report](https://github.com/Cujuju/gpui-toolkit/issues/42#issuecomment-8107467853),
[its X11 window correction](https://github.com/Cujuju/gpui-toolkit/issues/42#issuecomment-8107509538),
[the automated run at 9ca2ee0](https://github.com/Cujuju/gpui-toolkit/issues/42#issuecomment-8107756556),
the rechecks at [7636b6e](https://github.com/Cujuju/gpui-toolkit/issues/42#issuecomment-8108379079) and
[50daec1](https://github.com/Cujuju/gpui-toolkit/issues/42#issuecomment-8109099124), and the
`eafac5a` [Orca and Fcitx5 report](https://github.com/Cujuju/gpui-toolkit/issues/72#issuecomment-8139115889).
A later run reproduced the Wayland two-button limit described above. The Glass window's
keyboard access passed on X11 at 170f269 and was not run on Wayland.

## Running the checks

```sh
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
```

The playground reads `APPDATA` before `XDG_CONFIG_HOME` on every platform. Point both
at a new empty folder, for the playground process only.

macOS and Linux:

```sh
dir=$(mktemp -d)
env APPDATA="$dir" XDG_CONFIG_HOME="$dir" cargo run --locked -p playground
```

Windows PowerShell:

```powershell
$dir = (New-Item -ItemType Directory (Join-Path $env:TEMP "gpui-playground-$(New-Guid)")).FullName
cmd /c "set APPDATA=$dir&& set XDG_CONFIG_HOME=$dir&& cargo run --locked -p playground"
```

Capture only the playground and a patterned background window made for the test.
Record the commit, OS version, GPU, scale and input language with each result.
