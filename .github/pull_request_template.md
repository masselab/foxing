## Summary

What changes and why.

## Verification

Commands you ran and what they showed. New behaviour comes with a test that fails without the change.

- [ ] `./scripts/lint_no_comments.sh`, `./scripts/lint_ui_structure.sh`, `./scripts/lint_css_spacing.sh`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] UI changes: `./scripts/islands_e2e.sh` and `./scripts/eval_ui_harmony.sh`
