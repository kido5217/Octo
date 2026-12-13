# dev-environment Specification

## Purpose

Defines the reproducible, Nix-pinned development environment for Octo: the toolchain the project guarantees, the tools the dev shell must expose, the hermetic build of the `octo` binary, the `just` task entrypoints, and the guarantee that all of it works without direnv.

## Requirements

### Requirement: Pinned toolchain
The project SHALL declare its Rust toolchain in `rust-toolchain.toml` and every flake evaluation SHALL resolve exactly that toolchain, locked by `flake.lock`.

#### Scenario: Fresh clone gets the pinned compiler
- WHEN a clean checkout on a host with no Rust installed evaluates the flake
- THEN `nix develop` provides a `rustc` whose version is fixed by `rust-toolchain.toml` + `flake.lock`, and repeated evaluations resolve the same version

### Requirement: Development shell
Entering the default dev shell SHALL provide the full inner-loop tool set: cargo, rustc, clippy, rustfmt, `rust-analyzer`, `just`, `cargo-watch`, `cargo-nextest`, `mold`, plus all native build inputs of the `octo` package.

#### Scenario: Tools available on entry
- WHEN a developer runs `nix develop` in the project root (or `direnv allow` with nix-direnv)
- THEN each tool above is on `PATH` without further installation

### Requirement: Hermetic package build
`nix build` SHALL compile the `octo` binary reproducibly from the checked-in sources and `Cargo.lock`, independent of any user-level cargo cache, and the built binary SHALL execute.

#### Scenario: Build from clean state
- WHEN `nix build` runs on a clean checkout with empty user cargo cache
- THEN `./result/bin/octo` exits successfully

### Requirement: Task entrypoints
The `justfile` SHALL expose `fmt`, `clippy`, `test`, `build`, `run`, `release`, and `clean` as the canonical task entrypoints, each runnable from the dev shell.

#### Scenario: Checks and build via just
- WHEN `just clippy`, `just test`, and `just build` are run in the dev shell at project root
- THEN clippy and the test suite execute against the workspace and `build` produces the `octo` debug binary

### Requirement: Environment entry is optional
Automatic shell entry via `.envrc` (`use flake`) SHALL be an enhancement, not a dependency; the flake SHALL remain fully usable through explicit `nix develop` and `nix build` without direnv.

#### Scenario: No direnv present
- WHEN direnv is not installed or configured on a host
- THEN `nix develop`, `nix build`, and the `just` recipes still work unchanged
