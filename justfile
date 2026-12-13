# Octo task runner — thin cargo wrappers; run inside the dev shell (`nix develop`).

# Format all sources
fmt:
    cargo fmt

# Lint with warnings as errors
clippy:
    cargo clippy --all-targets -- -D warnings

# Run the test suite (interim default: cargo test — see design.md open questions)
test:
    cargo test

# Debug build
build:
    cargo build

# Run the binary
run:
    cargo run

# Optimized build
release:
    cargo build --release

# Remove build artifacts
clean:
    cargo clean
