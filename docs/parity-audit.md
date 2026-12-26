# Parity audit

This audit compares the native toolkit with
[solidjs-toolkit at 95b18f5](https://github.com/Cujuju/solidjs-toolkit/tree/95b18f5a13b552f93ab73a9059c32b6c3b9c74cf/packages).
[PORT.md](../PORT.md) records what each phase delivered. This page records what the
register's one-line summaries leave out, and what is still unproven.

**Status: in progress.** Phases 1, 3, 5, 6 and 7 are on main at 465885c. Phases 2 and 4
are not. No parity claim is made until both have landed and the integrated revision
has been checked on each platform.
[#9](https://github.com/Cujuju/gpui-toolkit/issues/9) stays open until then.

## Packages

Test counts are upstream declarations, with a parameterized test counted once.
They measure how much behavior there is to compare. They are not a coverage target.
"Test names compared" means each upstream test name was read beside the native tests,
and unclear cases were checked in the code. It does not mean every test was ported.

| Package | Upstream tests | Phase | Compared |
| --- | ---: | ---: | --- |
| accordion-dock | 322 | 3 | Test names compared, gaps below |
| tiling-window-manager | 202 | 3 | Test names compared |
| pill-number-picker | 148 | 4 | Waiting for phase |
| hooks | 145 | 1 | Test names and exports compared |
| pill-date-picker | 141 | 4 | Waiting for phase |
| kv-tooltip | 124 | 2 | Waiting for phase |
| context-menu | 100 | 2 | Waiting for phase |
| virtual-log | 70 | 5 | Test names compared |
| electron-updates | 69 | 7 | Test names and exports compared |
| electron-notices | 62 | 5 | Test names compared |
| chip-flyout | 55 | 4 | Waiting for phase |
| pill-toggle | 54 | 4 | Waiting for phase |
| tri-state-chip | 54 | 4 | Waiting for phase |
| anchored-popover | 50 | 2 | Waiting for phase |
| editable-list-row | 50 | 4 | Waiting for phase |
| hold-action | 40 | 4 | Waiting for phase |
| capacitor-live-updates | 37 | — | Excluded in PORT.md |
| seg-buttons | 37 | 4 | Waiting for phase |
| editable-list-flyout | 36 | 4 | Waiting for phase |
| pattern-workshop | 34 | 6 | Test names and exports compared |
| collapsible | 32 | 4 | Waiting for phase |
| glass | 28 | 2 | Waiting for phase |
| select-flyout | 28 | 4 | Waiting for phase |
| glass-menu | 25 | 2 | Waiting for phase |
| alert-dialog | 23 | 2 | Waiting for phase |
| electron-demo-screenshots | 10 | 7 | Test names and exports compared |

## Behavior the register does not name

Check each of these when its phase lands. Record a reason for any that is excluded.

- **pill-toggle:** mixed, loading and read-only states, the eye variant, Enter does nothing, held Space.
- **pill-number-picker:** precision, excluded zero, commit rules, inline editor, segments, collapse.
- **pill-date-picker:** color ramp, row states, custom rows, pop-out.
- **seg-buttons:** radio group roving with wrap, skipped disabled items, right-to-left, stable bold width.
- **collapsible:** persistence, lazy content, unmount on close, inert closed content.
- **hold-action:** shapes, placement, direction, easing, a second pointer.
- **chip-flyout:** selected items hoisted once per opening, Clear, badges.
- **editable-list-row:** deferred rename, focus return.
- **kv-tooltip:** hide on scroll, suppression after a press, one tooltip at a time, description always available.

## Preliminary comparison of phases 2 and 4

This compares source code only. No test was run and no gap below was reproduced. It covers phase 2 at
9bae8b8 and phase 4 at 2005fee, which builds on 8c0dae8. Check changed files again once both
are on main. Packages with no entry had only smaller API differences or GPUI limits.

Phase 4 has since moved to dea3be7. Its source and tests now address every phase 4 entry below
except the order of chip labels in some languages. Swedish, for example, sorts å, ä and ö after z.
That stays open in [#55](https://github.com/Cujuju/gpui-toolkit/issues/55). The entries stay
until they are checked again on main.

Phase 2 has moved to 6ead0ec. Its source and tests address the touch, empty `extra` and submenu
entries. The tooltip's tab stop and description remain in [#58](https://github.com/Cujuju/gpui-toolkit/issues/58). At that
revision a held key could confirm a failed dialog again or act on a reopened one
([#57](https://github.com/Cujuju/gpui-toolkit/issues/57)). A fix is on that branch in 4774667 and is
not checked here yet.

| Package | Phase | Possible gaps |
| --- | --- | --- |
| kv-tooltip | 2 | Plain text is not a tab stop unless the host asks. The description is on the wrapper, not the focused control ([#58](https://github.com/Cujuju/gpui-toolkit/issues/58)). An `extra` that renders nothing still opens a panel. Offsets and widths are fixed. |
| anchored-popover | 2 | |
| alert-dialog | 2 | A touch that began before it opened can confirm it ([#52](https://github.com/Cujuju/gpui-toolkit/issues/52)). |
| glass-menu | 2 | |
| glass | 2 | |
| context-menu | 2 | Filtering out the row of an open nested submenu leaves that level active. |
| pill-toggle | 4 | |
| seg-buttons | 4 | |
| tri-state-chip | 4 | |
| collapsible | 4 | |
| hold-action | 4 | |
| select-flyout | 4 | |
| editable-list-row | 4 | Rename and Delete have no visible tooltip. The row menu opens only from a right click. |
| editable-list-flyout | 4 | The host must decline dismissal itself while its own layer is open. It opens only below the start or end. |
| chip-flyout | 4 | Sorting ignores the locale ([#55](https://github.com/Cujuju/gpui-toolkit/issues/55)). The search field keeps its first accessible name. |
| pill-number-picker | 4 | The open anchor has no "Confirm" hint. The editor keeps its first accessible name. No gap option. |
| pill-date-picker | 4 | A valid date cannot show unknown days. A custom row keeps the default accessible name. No gap option. |

## Differences in landed phases

- **accordion-dock, breadcrumb arrows:** upstream reverses Left and Right in right-to-left
  layouts. The native bar always reads left to right. Tracked in
  [#18](https://github.com/Cujuju/gpui-toolkit/issues/18), which needs phase 4's reading direction.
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
  the original app after an interrupted swap, and it opened again.
  [PORT.md](../PORT.md) lists what those runs covered. Still unproven are automatic restart after
  an interrupted swap on macOS, Developer ID and notarized acceptance, real App Translocation, a
  real UAC prompt and an NSIS update. Tracked in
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
height, or changes its own on every render, can resize the popup without end. `Renderer` documents
this.

These limits remain in the log:

- **Two mouse buttons at once:** on Wayland, GPUI forgets that the left button is down once another
  button is released, so the next move ends the mouse's hold. On Windows, GPUI stops following the
  mouse outside the window at the same point. A left release outside is then missed, and the log
  stays held until the pointer returns or the window loses focus.
- **Control on macOS:** GPUI reports a left release as a right one while Control is down, and hides
  that Control was down. If Control was pressed after the button, the log stays held until the
  mouse moves. [A macOS run](https://github.com/Cujuju/gpui-toolkit/issues/49#issuecomment-8093449444)
  with synthetic AppKit events reproduced this, without a physical mouse. The two-button limits
  come from reading the source. All are tracked in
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

[Accessibility tests](../crates/cujuju-ui/tests/dock_accessibility.rs) read GPUI's tree, which
omits the current-page mark. A UI Automation client on Windows 11 read `current=page` from the
last breadcrumb of a running window, and from the new last one after the path was shortened.
No screen reader has been run.

## Platform limits

Source findings come from reading GPUI 0.3.0 and its platform crates. They have not
been observed on hardware.

| Area | Finding | Basis |
| --- | --- | --- |
| Touch | No touch events found in the Windows, macOS or Linux backends. Tests use GPUI's own dispatch. Tracked in [#12](https://github.com/Cujuju/gpui-toolkit/issues/12). | Source |
| Reduced motion | Apps can set `App::set_reduce_motion`, and components honor it. No backend was found that reads the OS preference. | Tests for the app setting, source for the OS |
| Window blur | An app can ask for the desktop behind a window to be blurred on Windows, macOS and some Wayland compositors. GPUI does not report whether it happened. | Source |
| Current page | AccessKit's Windows adapter reports it. No use of it was found in the macOS or Linux adapters. | Windows run, source for the others |
| Element blur | No API was found to blur content inside a window, so in-window panels need an opaque or tinted fallback. | Source |
| X11 work area | GPUI returns the full display, so automatic notice placement cannot avoid panels and uses the bottom right. | Source |
| Wayland notices | Inline or host delivery. No overlay window. | [PORT.md](../PORT.md) |

## Evidence matrix

Collect this on the final integrated revision. Automated rows run everywhere. Other
rows need a person or a visible desktop.

| Check | Windows 11 | Windows 10 | macOS | Linux |
| --- | --- | --- | --- | --- |
| Format, build, tests, Clippy | Pending | Pending | Pending | Pending |
| Screen reader names, roles and focus | Pending | Pending | Pending | Pending |
| Screen reader announcement of a tooltip's rows on a plain trigger, and on a wrapped button with its own description ([#58](https://github.com/Cujuju/gpui-toolkit/issues/58)) | Pending | Pending | Pending | Pending |
| IME composition and candidate window | Needs a second input language | Pending | Pending | Pending |
| Window blur over a patterned test window | Not visible over remote desktop | Pending | Pending | Pending |
| Mixed scale and moving between displays | Needs a second display | Pending | Pending | Pending |
| 100,000-row scrolling, frame times | Remote display only | Pending | Pending | Pending |
| Two windows, Escape and focus isolation | Pending | Pending | Pending | Pending |
| Physical touch | No digitizer | Pending | Not applicable | Pending |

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
