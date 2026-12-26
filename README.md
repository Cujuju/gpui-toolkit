# Cujuju GPUI Toolkit

Native Rust controls and workspace tools built directly on [GPUI](https://gpui.rs/).
The playground hosts shared input and window interactions, clipping and
gesture fixtures, and a controlled tri-state filter.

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
- **Tri-state filters** starts with one neutral, one included and one excluded value.

The last page, appearance and note are saved as separate JSON files under
`cujuju-playground` in the user configuration directory (APPDATA, XDG_CONFIG_HOME
or the home directory's .config). The event log stays in memory and uses UTC.

Click a chip or move focus with Tab and Shift+Tab. Space and Enter cycle the
focused chip through included, excluded and unselected. The host owns the
selection and applies each proposed state.

The playground uses GPUI runtime shaders so a separate Metal compiler is
unnecessary for the macOS build. Linux builds enable Wayland and X11.

## Shared APIs

Register [input key bindings](crates/cujuju-ui/src/input/mod.rs) once at startup.
Create a focusable field with `cx.new(|cx| TextInput::new("", cx))` and observe
the entity for changes. Check `is_composing()` before committing edits.

The [hooks](crates/cujuju-ui/src/hooks/mod.rs) use GPUI entity and frame lifetimes.
Keep each Escape owner in its view and route keys from a shared focus ancestor.
Supply the panel first in `set_bounds`, followed by any anchors. For draggable views,
call `observe_drag` at construction, capture `escape_drag` before dismissal handlers,
and put `drag_target` last in a relative container. Mount `drag_click_guard()` once
at the window root so releases after unmount cannot activate parent controls.

## Workspace

- [cujuju-core](crates/cujuju-core/src/lib.rs) holds editing, settings and filter models.
- [cujuju-ui](crates/cujuju-ui/src/lib.rs) provides GPUI controls, theme tokens and hooks.
- [cujuju-workspace](crates/cujuju-workspace/src/tab_strip.rs) decides when tab labels fold and reopen.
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
