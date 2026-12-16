# KaiAI Rust Workspace

Workspace Rust duy nhất cho KaiAI. Entry point: `crates/kai-discord`.

```bat
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release
```

Binary phát hành: `target/release/kai.exe` trên Windows.
