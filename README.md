# Cujuju GPUI Toolkit

Native Rust controls and workspace tools built directly on [GPUI](https://gpui.rs/).
The playground hosts shared input and window interactions, clipping and
gesture fixtures, a controlled tri-state filter, tiling and docking workspaces, and
the control set.

## Run the playground

Install stable Rust and the [GPUI platform prerequisites](https://github.com/zed-industries/gpui#readme).
From the workspace root run

```sh
cargo run --locked -p playground
```

- **Foundation** shows a 400 ms debounced query, a saved note, window state
  and a restartable async action. Ctrl+K selects the query.
- **Clipping & gestures** puts a floating panel inside narrow and scrolling
  parents. Try Escape during a drag and check that only the cancellation is logged.
- **Pattern workshop** builds rules from message selections, word lists or regex. Try a preset, edit the examples, apply the rule and reopen it from the compact builder.
- **Tri-state filters** starts with one neutral, one included and one excluded value.
- **App updates** runs the real updater on releases it signs in a temporary folder. Damage a
  download, retry, switch channels and install. Installing only shows the command.
- **Workspace** has three sections. **Tiles** docks, swaps, tabs, folds and resizes tiles.
  **Dock** floats, pins and reorders panels, and opens them in their own windows.
  **Path columns** opens a column for each choice, with breadcrumbs above.
- **Surfaces** shows popovers, a context menu, confirmations, tooltips and the menu tint.
  Open the blurred window to compare desktop blur with the solid fallback.
- **Controls** shows chips and chip panels, pickers, segments, toggles, hold
  actions, sections and editable lists. Under **Color swatches**, click the color picker
  and choose **+** to mix a color. Right-click a saved color to delete it.
  Save the name "fail" to see a refused edit.

The last page, appearance, note, dock layout and menu tint are saved as separate JSON files under
`cujuju-playground` in the user configuration directory (APPDATA, XDG_CONFIG_HOME
or the home directory's .config). The event log stays in memory and uses UTC.

Click a chip or move focus with Tab and Shift+Tab. Space and Enter cycle the
focused chip through included, excluded and unselected. The host owns the
selection and applies each proposed state.

The playground uses GPUI runtime shaders so a separate Metal compiler is
unnecessary for the macOS build. Linux builds enable Wayland and X11.

## Shared 3D views

Run `cargo run --locked -p playground --features three` and open **3D scene**.
Click to switch camera angles. Right-click the chart to toggle its GPUI labels.

Add [cujuju-three](crates/cujuju-three) only to apps that need 3D. Use its
`three_rs` re-export for scene and camera types. The default Windows playground
and UI crate have no three-rs or wgpu dependency. Linux GPUI uses its own wgpu.

1. Copy the [workspace GPUI patches](Cargo.toml) into the host workspace root.
   Cargo ignores patches in dependencies. Keep every GPUI crate on Cujuju/gpui
   `6217a81d130f4790b16876a5b3c32eed311f82b4` when upgrading the toolkit.
2. Keep a `ThreeView::default()` per viewport alongside the scene and camera.
   Update the camera aspect in the GPUI canvas prepaint callback. Call
   `view.prepare(bounds, dirty, &mut scene, &mut camera, window, cx)`.
   Mark the view dirty and notify GPUI after changing scene or camera state.
   Clear dirty only after receiving `Ok(Some(frame))`.
3. Pass the frame to the paint callback. Call `frame.paint(window)` before
   drawing labels projected with the same camera. See the [chart](playground/src/three.rs).

Empty bounds skip the draw. Unchanged views reuse their last image. Only Windows
supports shared textures today. Other platforms return an unsupported error.
Each adapter has one DX12 device while views are mounted. Views keep independent
renderers, depth buffers and shared textures. GPUI and three-rs order reads and
writes with a shared fence. No CPU pixel copy or second presentation pass is needed.

## Shared APIs

Register [input key bindings](crates/cujuju-ui/src/input/mod.rs) once at startup.
Create a focusable field with `cx.new(|cx| TextInput::new("", cx))` and observe
the entity for changes. Check `is_composing()` before committing edits.
Multiline inputs leave Cmd+Enter and Ctrl+Enter to the host. Use `input::INPUT_CONTEXT`
for additional bindings. Set `TextInputStyle::row_height` on plain multiline fields to
match the height available in the host. Use `.tab_stop(false)` for a directly focused
editor that should stay out of the toolbar Tab order.

Forward left presses on a custom frame’s padding to `TextInput::press_padding`. Update
theme colors, accessible names and hints with `set_style`, `set_aria_label` and
`set_placeholder` to preserve editing state. For multiline forms, use
`.submit_on_enter()` and call `cx.stop_propagation()` in the host’s Enter handler.
Skip submission while `is_composing()`. Shift-Enter inserts a newline.

Use `.soft_wrap()` on multiline inputs to navigate and select by visual row.
Use `.filter_controls()` to drop control characters from pasted and native input.
Multiline fields keep line feeds. Neither option changes the default behavior.

Use `.masked(true)` for password fields. Masking hides the accessibility value,
blocks copy and cut, and withholds text from native range queries. The host still
has access through `text()`. Use `set_masked` to reveal the value or hide it again
without changing the selection.

Create a swatch with `cx.new(|cx| ColorPicker::new("#fa7815", window, cx))`.
Subscribe to `ColorPickerEvent` for live changes, commits, cancellations and saved colors.
For a custom palette section or initial saved colors, pass a `CompactColorPicker` entity
to `ColorPicker::with_panel`. Hosts can also embed either editor directly.
Cancel in the full editor returns to the palette. Cancel in the palette restores the
opening value. Saved colors persist independently for the lifetime of the editor.
Use `with_palette`, `with_tokens` or `with_tooltip` to customize the panel.
`with_colors(false)` leaves the host sections and actions. The trigger reports
`OpenChanged` for host checkpoints. The droplet opens the macOS system sampler,
a Windows crosshair spanning the virtual desktop, or an X11 crosshair.
On Wayland, the desktop must provide the XDG Screenshot portal’s `PickColor` method.
Click to choose a color or press Escape to cancel. Sampling preserves opacity.

Use `.with_style(...)` for per-control overrides. For example, give `SegStyle::active`
a GPUI `StyleRefinement` with your fill, border and text colors. Unset fields retain the
control defaults. See the [pickers and segments](playground/src/controls.rs) and
[menus, sliders, dialogs and tooltips](playground/src/surfaces.rs). Pass trigger bounds
in window coordinates to `ContextMenu::open_anchored`. Use `MenuItem::hold_to_confirm`
to require a continuous pointer, Enter or Space press. Opt into
`.cancel_pointer_on_keydown()` on `HoldAction` or `ContextMenuOptions` to cancel
a pending pointer confirmation when a key is pressed in that window. Keyboard holds
continue normally. Check `take_suppressed_click()` in a custom target’s click handler.

Use `.match_trigger_width()` for a select panel at least as wide as its anchor.
Use `.anchor_insets(edges)` to exclude trigger borders from panel width and placement.
Use `.round_offset()` on selects and context menus to match GPUI anchored placement.
With `.scroll_panel()`, the select scrolls its rows and padding together. List styles
apply to the panel after panel styles.
Use `.trigger_with_focus(...)` when a custom face needs to draw its own keyboard focus.
Set `SelectStyle::row_hover` to style pointer hover independently of keyboard navigation.
Selects and context menus can `.consume_outside_press()` to protect a canvas below.
Use `.occlude_backdrop()` to also block hover behind a visible panel.
For a mixed selection, pair `.mixed(true)` with `.value_text("Mixed")`. With
`.on_drag(...)`, display previews temporarily, persist only `SliderDrag::Commit`,
and discard the preview on `Cancel`. Keys still use the regular change listener.

For precision seeking, keep a `slider::ScrubHandle` per `slider::scrubber`.
Pointer and keyboard steps default to one unit. Use `.pointer_step(...)` for
rounding and `.key_step(...)` for the keyboard and accessibility grid.
Grabs and key actions notify even at unchanged values. Use `.without_keys()`
with `handle.key(...)` for host shortcuts and `handle.cancel()` to stop a drag.

The [hooks](crates/cujuju-ui/src/hooks/mod.rs) use GPUI entity and frame lifetimes.
Keep each Escape owner in its view and route keys from a shared focus ancestor.
Supply the panel first in `set_bounds`, followed by any anchors. For draggable views,
call `observe_drag` at construction, capture `escape_drag` before dismissal handlers,
and put `drag_target` last in a relative container. Mount `drag_click_guard()` once
at the window root so releases after unmount cannot activate parent controls.

[`TilingWorkspace`](crates/cujuju-ui/src/tiling/mod.rs) owns a layout tree and draws each tile
through your closure. Call `start_move` from a header's mouse down, and keep tile content in
entities you own so moves preserve it. Subscribe to `TilingEvent` to save the layout.

[`Dock`](crates/cujuju-ui/src/dock/mod.rs) holds panels as views, so their state survives
floating, pinning and separate windows. Change it with `edit` and `configure`. Save `settings()`
on `DockViewEvent` and hand it back to `restore`. A lazy panel's builder runs inside the dock's
update, so it must not read the dock. Wrap the window's root element in `track_held_space` so
holding Space pans a scrolling rail, and dialogs see Enter and Space released on the page. Also call
`track_activation_keys` while the app starts, so that dialogs can tell a new press from a held key.

[Popovers](crates/cujuju-ui/src/popover.rs), [menus](crates/cujuju-ui/src/context_menu.rs),
[dialogs](crates/cujuju-ui/src/alert_dialog.rs) and [tooltips](crates/cujuju-ui/src/tooltip.rs)
draw above clipping parents, close from the front and return focus. Keep each state entity in
your view. Render dialogs and context menus as children of the root view.

[Themes](crates/cujuju-ui/src/theme.rs) are set for the app with `Theme::apply` or for one window
with `Theme::apply_to`. Detached dock panels follow their dock's window. Native notice windows use
the app's theme unless `appearance.palette` is set.

Hosts managing their own popup window can render `Queue::tray_items()` with
[`notices::Tray::card`](crates/cujuju-ui/src/notices/tray.rs). Supply content, colors,
a live hit-region callback and an open handler. The host owns delivery acknowledgement
and advances the queue. The card handles the timer bar, fades and animation frames.

Use [`button` or `button_from`](crates/cujuju-ui/src/controls/button.rs) for a named target
with host text or icons. Attach the callback before `into_div()` to respect the disabled state.
Set each hover or focus style in one place. When tracking an explicit GPUI focus handle, set
`tab_stop(true)` on the handle to include it in keyboard navigation.

Pass a named button to [`shortcut_recorder`](crates/cujuju-ui/src/controls/shortcut.rs).
Set recording on Start, validate each mapped Key, and end recording on acceptance or Cancel.
For a row with a Clear button, use `focus_scope` and handle outside presses on that row. The host supplies key labels, system shortcut
registration, and cleanup on unmount. Tab stays available to the host.

Use [`checkbox`](crates/cujuju-ui/src/controls/checkbox.rs) for an independent toggle.
Call `into_div(window, cx)` to append a caption or tooltip. Place a
[`color_swatch`](crates/cujuju-ui/src/controls/color_swatch.rs) inside a named radio segment
so the segment owns focus and keyboard navigation. Put [`title_bar::drag_area`](crates/cujuju-ui/src/title_bar.rs)
beside custom caption buttons. See the Controls page and the Surfaces blur window.

Use [`form_field` and `input_group`](crates/cujuju-ui/src/controls/form.rs) for a
label above a field and actions joined to its edge. For a switch with a custom track
and thumb, pass both to `switch_from` and attach the action before `into_div`.

For an [embedded drawer](crates/cujuju-ui/src/modal.rs), place `dialog_backdrop` in a
positioned parent. Supply a named `dialog_frame`, header, scrollable body and footer
to `drawer`. The host handles Escape and restores focus. Call `cycle_panel_focus`
on Tab with non-tab-stop handles on the frame and after its last child.

Mount [`modal`](crates/cujuju-ui/src/modal.rs) while the dialog is open. Keep the frame scope
stable and track the last enabled tab stop on its final control. Remove the modal to restore
focus. The [Shortcuts example](playground/src/surfaces.rs) combines a custom dialog with
[`VerticalScrollbar::wrap`](crates/cujuju-ui/src/controls/scrollbar.rs). Reuse a scroll handle
across renders and mount `drag_click_guard()` at the window root.

Use [`ScrollArea`](crates/cujuju-ui/src/controls/scroll_area.rs) for an arrowless horizontal
or vertical scrollbar. Give the container a stable ID. Use `list` with a virtual list’s
scroll handle and `overlay` when the content already has padding for the thumb.

Wrap a button in [`HoldAction::target`](crates/cujuju-ui/src/controls/hold_action.rs) so that the
pointer, Enter and Space can hold it.

### GPUI version

`cujuju-ui` leaves GPUI default features off. Enable the features your app needs directly.
The workspace patches GPUI to a revision newer than the 0.3.0 release. Cargo ignores the patches of
a dependency, so an app must copy the `[patch.crates-io]` entries of [Cargo.toml](Cargo.toml).

### App updates

[cujuju-updates](crates/cujuju-updates/src/lib.rs) has no UI and reads the same signed GitHub
releases as `@cujuju/electron-updates`. Create an `Updater` with your HTTPS client as the
`Transport` and `SystemLauncher`. `check` and `download` block, so run them off the UI thread.
Follow `subscribe()`, call `quit_and_install` when the user accepts, and call `handle_quit` on
the way out, after the last chance to cancel. Windows apps need an NSIS installer that copies
itself to `update-seed.bin` in the install folder, which lets later updates download only changes.

A small release binary passes its arguments to `release::run_release_cli`. Run `keygen` once and
keep the private key outside the repo. Run `nightly` on each OS. When all have finished, run
`promote <version>`. Both accept `--dry-run`, which uploads nothing. Uploaded files are never
replaced: after an interrupted upload, `nightly` skips identical files and names any that you must
delete first.

### Screenshots

[cujuju-capture](crates/cujuju-capture/src/lib.rs) draws an app offscreen on a simulated clock.
Implement `Demo` to open a window and seed each scene, then call `capture_screenshots`. Report
page overflow from a tracked `ScrollHandle` to grow the image. Work must use GPUI's executors.
Repeat runs match on one machine. Fonts and GPUs differ between machines. Call
`promote_screenshots` before the release CLI to open a pull request with changed images.

```sh
cargo run --locked -p playground --features capture -- capture target/screenshots
```

### Pattern workshop

[cujuju-patterns](crates/cujuju-patterns/src/lib.rs) runs independently of GPUI.
Persist the complete `TextMatch` as JSON. Call `prepare_text` once per change, then
`check` for each message. A reason rejects the message. A local match with an
intent still requires the host's meaning check. The host owns alert delivery.
Use trusted expressions and bounded messages. Manual regex can backtrack.

[PatternBuilder](crates/cujuju-ui/src/patterns/builder.rs) emits `PatternChanged`,
including incomplete drafts. Echo accepted values with `set_value` synchronously.
[PatternWorkshop](crates/cujuju-ui/src/patterns/mod.rs) edits a snapshot and emits
`WorkshopEvent::Apply` or `Cancel`. Mount a fresh entity per session. Both accept
a `PatternHost` with an optional preview and meaning guidance. See the
[playground host](playground/src/patterns.rs) for event wiring.

## Workspace

- [cujuju-capture](crates/cujuju-capture/src/lib.rs) takes seeded screenshots offscreen.
- [cujuju-core](crates/cujuju-core/src/lib.rs) holds editing, settings and filter models.
- [cujuju-three](crates/cujuju-three/src/lib.rs) draws three-rs scenes into GPUI shared textures.
- [cujuju-ui](crates/cujuju-ui/src/lib.rs) provides GPUI controls, theme tokens and hooks.
- [cujuju-updates](crates/cujuju-updates/src/lib.rs) updates installed apps and publishes their releases.
- [cujuju-workspace](crates/cujuju-workspace/src/lib.rs) holds the tiling, dock and tab folding models.
- [playground](playground/src/main.rs) hosts the native demo and GPUI interaction tests.

The [port register](PORT.md) tracks remaining behavior and verification for each source package.
The project is in development. No crates are published.

## Check the workspace

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --workspace
```

The renderer-independent models can also be tested with
`cargo test --locked -p cujuju-core -p cujuju-workspace`.

## License

[MIT](LICENSE). Includes behavior and tests ported from
[Cujuju/solidjs-toolkit](https://github.com/Cujuju/solidjs-toolkit).
