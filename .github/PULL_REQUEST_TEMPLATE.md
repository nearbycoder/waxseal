## Summary

<!-- Briefly describe what this pull request changes and why. -->

## Related issue

<!-- Closes #123 -->

## Screenshots (for UI changes)

<!-- Include both Light (Paper) and Dark (Lamplight) renders if you changed the UI. -->

## Verification checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --locked --workspace --exclude waxseal-stt --exclude waxseal-llm --all-targets -- -D warnings` passes
- [ ] `cargo test --locked --workspace --exclude waxseal-stt --exclude waxseal-llm` passes
- [ ] `cargo xtask notices --check` passes (ran `cargo xtask notices` if dependencies changed)
- [ ] Updated docs or regenerated `docs/images/` via `cargo xtask screenshots` where applicable
- [ ] Tested both Light and Dark themes (if UI changed)
- [ ] Confirmed no confidential/personal data or unexpected network requests were introduced
