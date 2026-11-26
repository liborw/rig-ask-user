# AskUser

- Tool contract or keyboard behavior: read [README.md](README.md) before changing arguments, confirmation, or cancellation.
- Keep form transitions testable without Rig. Settle tool calls in the Rig adapter and render from form state without changing it.
- Run `cargo fmt --all -- --check`, `cargo clippy --all-targets`, and `cargo test`. For result changes, assert the JSON on the original call and verify that no user prompt is emitted.
