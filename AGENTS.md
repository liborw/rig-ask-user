# AskUserQuestion

- Tool contract or keyboard behavior: read [README.md](README.md) before changing arguments, confirmation, or cancellation.
- Keep form transitions testable without Rig. Keep prompt delivery in the Rig adapter and render from form state without changing it.
- Run `cargo fmt --all -- --check`, `cargo clippy --all-targets`, and `cargo test`. For delivery changes, assert that only summary confirmation emits a user prompt and that it targets the calling agent.
