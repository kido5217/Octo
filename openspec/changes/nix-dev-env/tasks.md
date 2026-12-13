# Tasks

## 1. Scaffolding: flake, toolchain, crate

- [x] 1.1 Add `flake.nix` (flake-parts; rust-overlay toolchain from `rust-toolchain.toml`; crane `packages.default` + `devShell` with `just`, `rust-analyzer`, `mold`, `cargo-watch`, `cargo-nextest`, `inputsFrom` the package), `rust-toolchain.toml` (stable; clippy, rustfmt, rust-src, rust-analyzer), the minimal crate (`Cargo.toml`, `src/main.rs` printing `octo <version>`), a committed `Cargo.lock` generated via ad-hoc `nix shell nixpkgs#cargo -c cargo generate-lockfile` (no flake dependency), and `.gitignore` (`/target`, `/.direnv`, `/result`, `/result-*` root-anchored); verify: `nix flake check` completes cleanly AND `nix build` then `./result/bin/octo` exits 0; ensure the generated `flake.lock` joins the commit (the pinned-toolchain scenario depends on it)

## 2. Task entrypoints

- [x] 2.1 Add `justfile` with `fmt`, `clippy`, `test`, `build`, `run`, `release`, `clean` as thin cargo wrappers; verify inside `nix develop`: `just fmt`, `just clippy`, `just test`, `just build`, `just run`, `just release`, and `just clean` all exit 0 on the stub crate, and `just clean` then `just build` regenerates `target/debug/octo`

## 3. Environment entry

- [x] 3.1 Add `.envrc` (`use flake`) and a README quick-start note (dev-shell entry; direnv optional); verify with `nix develop` that the shell exposes the tool set (`command -v cargo rustc clippy-driver rustfmt rust-analyzer just mold cargo-watch cargo-nextest` all succeed)

## 4. Integration check

- [x] 4.1 Walk every `dev-environment` spec scenario end-to-end on a clean copy of the working tree (fresh directory excluding `target/` and `result*` — files are not yet committed at this point, so no `git clone`; host has no system Rust anyway): flake-pinned rustc version, dev-shell tool set, hermetic `nix build` with cleared cargo env using the committed `Cargo.lock`, all seven `just` entrypoints (`./result/bin/octo` must print `octo <version>`), no-direnv path; record pass/fail per scenario

## Workflow follow-up

- Review gate on the final tree, commit, PR, merge after approval
- Archive the change once tasks and specs are synced
