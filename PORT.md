# SolidJS port register

Baseline [Cujuju/solidjs-toolkit at 95b18f5](https://github.com/Cujuju/solidjs-toolkit/tree/95b18f5a13b552f93ab73a9059c32b6c3b9c74cf/packages).
The inventory covers all 26 package manifests. Behavior discovery continues as each package is audited.
An unchecked item includes unverified work. Check a behavior only with linked evidence.
Split entries when individual cases have different outcomes. Record exclusions with a reason.

## [1. Foundation and native playground](https://github.com/Cujuju/gpui-toolkit/issues/2)

- [x] Open the native GPUI playground and route Tab, Shift+Tab, Enter and Space. [Playground and interaction tests](playground/src/main.rs)
- [ ] Recreate clipped parent fixtures, event logs and theme switching from the source playground.
- [ ] `hooks` — hotkeys, active window, debounce, async status and after-frame scheduling.
- [ ] `hooks` — settings, persisted maps and sets, appearance changes, visibility and measured bounds.
- [ ] `hooks` — outside clicks and scrolling, reserved screen edges and one Escape owner per dismissal.
- [ ] `hooks` — track drags through cancellation, lost release and focus loss. Suppress the trailing click.
- [ ] Exercise native text selection, composition, clipboard and editing history for shared input fields.

## [2. Surfaces and overlays](https://github.com/Cujuju/gpui-toolkit/issues/3)

- [ ] `glass` — panel and menu palettes, adjustable tint, settings controls, blur and opaque fallback.
- [ ] `glass-menu` — title, header actions, close control and scrollable content.
- [ ] `anchored-popover` — eight placements, clamping, anchor exclusion, nested ownership and dismissal veto.
- [ ] `alert-dialog` — Cancel focus, focus containment and return, backdrop immunity and pending confirmation.
- [ ] `context-menu` — cursor placement, nested hover timing, keyboard navigation, sliders, checks and button rows.
- [ ] `kv-tooltip` — key/value rows, hover intent, delayed dismissal, anchored placement and stable edge clamping.

## [3. Workspace](https://github.com/Cujuju/gpui-toolkit/issues/4)

- [x] `tiling-window-manager` — fold inactive labels first, reserve overflow controls and delay unfolding at the boundary. [Model and tests](crates/cujuju-workspace/src/tab_strip.rs)
- [ ] `tiling-window-manager` — normalize saved trees, enforce minimums, preserve or reflow neighbors and explain invalid placement.
- [ ] `tiling-window-manager` — resize, snap, align across layouts, show measurements, grow, push, scroll and restore after cancellation.
- [ ] `tiling-window-manager` — dock, swap, group, reorder, fold and overflow tabs. Support host actions, outside drops and overlay reporting.
- [ ] `tiling-window-manager` — collapse, peek, expand siblings, keyboard placement and keyboard divider edits.
- [ ] `accordion-dock` — vertical disclosure, horizontal rails, overflow, reordering, card layouts, content sizing and splitters.
- [ ] `accordion-dock` — pinning, auto-hide timing, detail chains, breadcrumbs, panel menus, keyboard commands and saved layouts.
- [ ] `accordion-dock` — preserve panel state through detach, window closure and redocking. Validate restored window bounds.

## [4. Controls and flyouts](https://github.com/Cujuju/gpui-toolkit/issues/5)

- [x] `tri-state-chip` — cycle, maintain disjoint ordered groups and preserve snapshots. [Model and tests](crates/cujuju-core/src/selection.rs)
- [x] `tri-state-chip` — controlled glyph variant, click and keyboard activation. [Control](crates/cujuju-ui/src/lib.rs) and [interaction tests](playground/src/main.rs)
- [ ] `tri-state-chip` — disabled state, custom cycle, label and glyph overrides, accessible announcements and remaining indicators.
- [ ] `chip-flyout` — multi and tri-state selection, active chips, stable group ordering, tabs, async search and focus return.
- [ ] `select-flyout` — list navigation, typeahead, scrolling, disabled options, selection and focus return.
- [ ] `editable-list-row` — activate, rename, commit on blur, retry failure, busy handling, confirmation, reorder and leading controls.
- [ ] `editable-list-flyout` — inline add, per-row permissions, selection, rename and delete within nested overlays.
- [ ] `seg-buttons` — group selection, individual actions, disabled states and tooltip host configuration.
- [ ] `pill-toggle` — controlled switch, focus, keyboard and disabled state.
- [ ] `pill-number-picker` — layouts, pop-out, bounds, accelerated repeat, spinbutton semantics and right-to-left navigation.
- [ ] `pill-date-picker` — supplied expiration ladder, days-to-expiration calculation, tooltip and selection.
- [ ] `hold-action` — staged holds, hover triggers, progress indicators, cancellation and click suppression.
- [ ] `collapsible` — animated disclosure, forced and manual opening, focus and reduced motion.

## [5. Logs and notices](https://github.com/Cujuju/gpui-toolkit/issues/6)

- [ ] `virtual-log` — keyed measurement, invalidation, follow mode, held rows, scroll-to-key and reading-position preservation.
- [ ] `virtual-log` — coalesced paging in both directions, scroll runway and momentum under live updates.
- [ ] `electron-notices` — keyed replacement, withdrawal, tone defaults, timers, pause, pinning, actions and custom content.
- [ ] `electron-notices` — tray, top and console layouts, overlay readiness, delivery toggles and window lifecycle.

## [6. Pattern matching](https://github.com/Cujuju/gpui-toolkit/issues/7)

- [ ] `pattern-workshop` — keyword, guided and manual expressions. Compare JavaScript lookarounds, backreferences, flags, Unicode and captures.
- [ ] `pattern-workshop` — filters, validation, interpolation, presets, live tests, editing and saved rule compatibility.

## [7. Desktop infrastructure](https://github.com/Cujuju/gpui-toolkit/issues/8)

- [ ] `electron-updates` — stable and nightly channels, signed manifests, verified staging, install on exit and recovery per OS.
- [ ] `electron-demo-screenshots` — seeded scenes, theme variants, readiness, sizing, deterministic capture and release integration.

## [8. Verification](https://github.com/Cujuju/gpui-toolkit/issues/9)

- [ ] Reconcile package exports, tests, design notes and playground cases with this register. Record any new cases or justified exclusions.
- [ ] Verify Windows, macOS and Linux input, accessibility, window scaling, motion, high-volume scrolling and multi-window behavior.

## Exclusions

- `capacitor-live-updates` distributes web bundles to a Capacitor runtime. Native desktop binaries use the updater in phase 7.
- DOM listeners, portals, CSS injection, Electron IPC and DevTools capture are platform mechanisms. Their user-visible behavior belongs in the relevant rows above.
