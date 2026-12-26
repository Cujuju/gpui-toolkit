# Cujuju GPUI Toolkit

Native Rust controls and workspace tools built directly on [GPUI](https://gpui.rs/).
The first playground demonstrates a controlled tri-state filter. It starts with one
neutral, one included and one excluded value. The two lists below the controls
show the application state after each change.

## Run the playground

Install stable Rust and the [GPUI platform prerequisites](https://github.com/zed-industries/gpui#readme).
From the workspace root run

```sh
cargo run --locked -p playground
```

Click a chip or move focus with Tab and Shift+Tab. Space and Enter cycle the
focused chip through included, excluded and unselected. The host owns the
selection and applies each proposed state.

The playground uses GPUI runtime shaders so a separate Metal compiler is
unnecessary for the macOS build. Linux builds enable Wayland and X11.

## Workspace

- [cujuju-core](crates/cujuju-core/src/selection.rs) maintains disjoint, ordered filter selections.
- [cujuju-ui](crates/cujuju-ui/src/lib.rs) renders the glyph variant of the tri-state chip.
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
