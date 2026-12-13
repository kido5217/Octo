# Proposal

## Why

Octo is a Rust project with no build or development tooling yet. On this NixOS host, a flake-based environment pins the toolchain and all dev/build dependencies per-project (`flake.lock`), so `just`-driven commands behave identically for the author, future agents, and CI — and the release binary builds reproducibly from day one.

## What Changes

- Add `flake.nix`: flake-parts flake exposing `devShells.default` (crane dev shell: rust toolchain, `just`, `rust-analyzer`, `mold`, `cargo-watch`, `cargo-nextest`, plus the package's own build inputs) and `packages.default` (crane-built `octo` binary).
- Add `rust-toolchain.toml`: stable channel with `clippy`, `rustfmt`, `rust-src`, `rust-analyzer` components; consumed by rust-overlay (`rust-bin.fromRustupToolchainFile`).
- Add `justfile`: task entrypoints (`fmt`, `clippy`, `test`, `run`, `build`, `release`, `clean`) wrapping cargo.
- Add `.envrc` (`use flake`) for automatic shell entry when direnv/nix-direnv is used.
- Add `crates/`-free minimal Rust workspace root: a `Cargo.toml` + `src/main.rs` (prints `octo <version>`) plus a committed `Cargo.lock` (generated with ad-hoc `nix shell nixpkgs#cargo -c cargo generate-lockfile`, no flake dependency) so the flake builds hermetically and the dev loop has a first check (kept minimal; the engine design itself is IDEA.md's scope, not this change's).

## Capabilities

### New Capabilities
- `dev-environment`: reproducible Nix-pinned development environment and packaging — toolchain pinning, dev shell contents, hermetic package build of the `octo` binary, and `just` task entrypoints.

### Modified Capabilities
(none — no existing specs)

## Impact

- New root files created: `flake.nix` (+ `flake.lock` — generated on first nix invocation and **committed** alongside the rest; the pinned-toolchain scenario depends on it), `rust-toolchain.toml`, `justfile`, `.envrc`, `Cargo.toml`, `Cargo.lock` (committed), `src/main.rs` (prints `octo <version>`), and `.gitignore` (`/target`, `/.direnv`, `/result`, `/result-*` — the file does not exist yet).
- `README.md` gains a quick-start note (dev-shell entry, direnv optional) in task 3.1.
- No runtime code or data paths affected (engine not yet built).
- Host requirement: Nix ≥ 2.31.2 with flakes (crane 0.22's floor; host runs 2.35.6 — satisfied).
