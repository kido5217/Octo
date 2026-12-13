# Design

## Context

See proposal.md — Why. Constraints: NixOS host, Nix 2.35.6 with flakes, user-level (no sudo); single primary system `x86_64-linux`; Rust engine chosen (IDEA.md D16); repo currently has no Rust code. Toolchain/build practices below were verified against upstream docs and current maintenance signals during the explore session.

## Goals / Non-Goals

**Goals:**
- One lockfile pins nixpkgs, toolchain, and build tooling for humans, agents, and CI.
- Fast cargo inner loop; nix for hermetic verification (`nix build`) later mirrored by CI.
- Task surface small enough to memorize.

**Non-Goals:**
- Cross-compilation matrix, Windows/macOS support, container images, CI workflows (later changes).
- Engine design itself (IDEA.md scope).
- Rust project scaffold beyond the minimum crate that makes the flake buildable.

## Decisions

1. **Toolchain via rust-overlay (oxalica), not fenix or plain nixpkgs.**
   `pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml` reads the standard rustup toolchain file; component hashes are prefetched in-tree so evaluation is pure/offline ([rust-overlay README](https://github.com/oxalica/rust-overlay)). fenix offers the same shape but lost maintenance ground: devenv replaced fenix with rust-overlay citing "better maintained" (devenv.sh blog, 2025-08-22). Plain `pkgs.rustc` would weld the compiler version to the nixpkgs pin. `rustup` inside the shell is rejected as non-hermetic.

2. **flake-parts, not flake-utils.**
   The NixOS wiki records flake-utils as "largely discouraged"; flake-parts gives module-organized `perSystem` output with no cost at this scale.

3. **crane for `packages.default` and the dev shell.**
   Crane caches crates so dep rebuilds only follow `Cargo.lock` changes, and `craneLib.devShell` with `inputsFrom = [ octo ]` keeps shell inputs identical to build inputs ([crane.dev/local_development](https://crane.dev/local_development.html)). Upstream is active (0.22.0, 2025-12-26) and requires Nix ≥ 2.31.2 ([crane changelog](https://github.com/ipetkov/crane/blob/master/CHANGELOG.md)) — host satisfies. Alternatives: `rustPlatform.buildRustPackage` (simpler, no crate cache, no devShell synergy) and crate2nix (import-from-derivation slows evaluation — [crate2nix's own getting-started docs](https://nix-community.github.io/crate2nix/10_getting_started/10_flake_template_new/) warn).

4. **`just` as the task runner, cargo as the engine.**
   Recipes stay thin cargo wrappers so behavior outside nix is obvious; heavy checks are also reachable as nix targets later. `mold` is provided in the shell but not yet wired as default linker (see Open Questions).

5. **`rust-toolchain.toml` pins `stable` with `clippy`, `rustfmt`, `rust-src`, `rust-analyzer`.**
   `latest` stable tracked through flake.lock rather than a dated pin — bumping is a lockfile update, reviewable and revertable.

6. **Minimum buildable crate in scope.**
   `Cargo.toml` + `src/main.rs` printing `octo <version>` (e.g. `octo 0.1.0`) so the spec's build/test scenarios are executable and the binary-run checks have a fixed oracle; `Cargo.lock` is committed (crane needs it; the hermetic-build scenario depends on it). Bootstrap: the lockfile is generated with ad-hoc `nix shell nixpkgs#cargo -c cargo generate-lockfile` before any flake evaluation, so no task depends on the flake to produce a file the flake needs. Anything beyond that is a later change.

## Risks / Trade-offs

- [rust-overlay breaking upstream] → flake.lock pins its rev; bump intentionally.
- [crane tracking nixpkgs-unstable] → same pinning story; if crane and nixpkgs drift apart, `nix flake update` is a single reviewable commit.
- [`inputsFrom` makes the dev shell heavyweight (pulls build inputs)] → acceptable trade for shell/build parity; slim shell variant can be a later module option.
- [direnv adds host setup] → kept optional by spec; plain `nix develop` path is first-class.

## Open Questions

- Wire `mold` as default linker via `.cargo/config.toml` later, if link times hurt (dev-only; does not affect artifacts). Interim default: do not wire it; `mold` is present in the shell, unused.
- `just test` interim default is `cargo test` (decided, implemented in task 2.1); revisit switching it to `cargo nextest run` when the first real test suite lands — the deferral is about revisiting, not about what to write now.
