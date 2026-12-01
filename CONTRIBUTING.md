# Contributing to Waxseal

Thank you for your interest in contributing to Waxseal. Waxseal is free and open source under the [MIT License](LICENSE), and contributions — bug reports, documentation improvements, template additions, accessibility fixes, and code — are welcome.

## Development setup

Follow [docs/BUILDING.md](docs/BUILDING.md) for full prerequisite installation, Rust toolchain setup (`rust-toolchain.toml`), engine builds, and platform-specific commands on macOS, Windows, and Linux.

For most UI and core-logic changes, you do not need CMake or the C++ engine crates:

```sh
cargo build
cargo test
```

## Formatting and lints

Before opening a pull request, run the exact same checks that CI runs:

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --exclude waxseal-stt --exclude waxseal-llm --all-targets -- -D warnings
cargo clippy --locked -p waxseal --features autopilot -- -D warnings
cargo test --locked --workspace --exclude waxseal-stt --exclude waxseal-llm
cargo xtask notices --check
```

If you changed dependencies in `Cargo.toml` or `Cargo.lock`, regenerate the notices file and commit it:

```sh
cargo xtask notices
```

## Project principles

- **Local-first and private.** Audio, transcripts, and notes must never leave the user's computer. Never add analytics, telemetry, crash uploaders, or account requirements.
- **No unsafe Rust in the app crate.** `crates/waxseal` uses `#![deny(unsafe_code)]`; platform FFI lives only inside dedicated modules where needed.
- **Keep the UI calm and accessible.** Every interactive control must have an accessible name and work cleanly with keyboard navigation, Space/Return, and Escape. Test both Light (Paper) and Dark (Lamplight) themes at both the minimum window size (`860×580`) and the default size (`980×680`).
- **Keep tests fast and deterministic.** Headless UI tests run in-process without opening windows, audio devices, keychains, or network sockets.

## Adding a UI test or screenshot

1. **Add or update a scene** in [`crates/waxseal/src/scenes.rs`](crates/waxseal/src/scenes.rs) using fictional sample data only (never real personal information). Every entry in `SCENES` is automatically rendered and audited for unnamed controls, duplicate keys, and out-of-reach focusable elements in both themes at `860×580` and `980×680` by `every_scene_renders_*` in [`crates/waxseal/src/ui_tests.rs`](crates/waxseal/src/ui_tests.rs).
2. **Write a behavioral UI test** in [`crates/waxseal/src/ui_tests.rs`](crates/waxseal/src/ui_tests.rs) using the headless `Runtime` helpers (`open_light`, `click`, `key`, `type_text`, `a11y`).
3. **Inspect rendered pixels** for your scene in both themes:
   ```sh
   cargo run -p waxseal -- --scene <name> --size 980x680 --scale 2 --theme light --snap /tmp/<name>-light.png
   cargo run -p waxseal -- --scene <name> --size 980x680 --scale 2 --theme dark --snap /tmp/<name>-dark.png
   ```
4. **Regenerate documentation and website screenshots** if your change updates a documented screen:
   ```sh
   cargo xtask screenshots
   ```
   All documentation and website screenshots live in `docs/images/` and are produced by this single command.

## Submitting a pull request

- Keep pull requests focused on one change where practical.
- Fill out the [pull request template](.github/PULL_REQUEST_TEMPLATE.md).
- Include before/after screenshots for UI changes (light and dark themes).
- Make sure all GitHub Actions checks (Linux, Windows, macOS, Markdown links, and website check) pass.

By contributing to Waxseal, you agree that your contributions will be licensed under the [MIT License](LICENSE).
