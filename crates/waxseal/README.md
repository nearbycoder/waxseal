# waxseal (the app)

The Waxseal desktop app: Rune UI, background services, tray. See the repository's
[README](../../README.md) and [ARCHITECTURE](../../ARCHITECTURE.md).

## Develop

```sh
rune dev                      # live-patches src/ui/**/*.rs and src/theme.rs
cargo run -p waxseal -- --list-scenes
cargo run -p waxseal -- --scene library --snap preview.png
cargo test -p waxseal         # headless UI tests (src/ui_tests.rs)
```

## Rune pin

Pinned to Rune `dev` revision `12223125fde3`. Update `rune` and every `[patch.crates-io]` entry
together, then run `rune check --pins-only`.
