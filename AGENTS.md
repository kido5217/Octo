# Octo

Personal data-pipelines orchestrator. Architecture and settled decisions: `IDEA.md` — read it before designing or naming anything; it is the single source of truth for domain vocabulary and the D1–D27 decision log.

## Dev environment

Everything runs through Nix. The pinned toolchain (`rust-toolchain.toml` + `flake.lock`) is the only Rust the project recognizes: plain `cargo` outside a Nix invocation uses the host toolchain and its results don't count.

- Enter the shell: `nix develop` (or `direnv allow` — `.envrc` is `use flake`, optional).
- Task entrypoints are the `just` recipes: `fmt`, `clippy`, `test`, `build`, `run`, `release`, `clean`. Run them from the dev shell.
- `rust-analyzer` comes from the toolchain components — trimming `components` in `rust-toolchain.toml` silently drops the LSP.
- `mold` is on PATH but unwired (deliberate open question in the change design); wiring it means updating that design first.
- `just test` is `cargo test` until a real test suite exists (interim default, recorded in the design).

**Nix sees only git-tracked files.** A brand-new file is invisible to `nix flake check` / `nix build` / `nix develop` until `git add -N <file>` (intent-to-add suffices). When Nix says "Path ... is not tracked by Git", that is the fix.

**Both lockfiles are committed** — `Cargo.lock` and `flake.lock`. Update pins deliberately: `nix flake update <input>` per input, one reviewable commit; a bare `nix flake update` moves everything together.

**Before committing:** `nix flake check` passes (from a tree where all files are at least intent-to-add; a dirty-tree warning is expected and fine). The build oracle is `nix build && ./result/bin/octo` printing `octo <version>`.

## Workflow

- Work is tracked as OpenSpec changes in `openspec/changes/<name>/` (proposal, specs, design, tasks). Validate with `openspec validate <name> --strict` before asking for review.
- **Every change lands through a topic branch and a pull request — no exceptions, including documentation-only edits and archive chores.** `main` is protected with admin enforcement: direct pushes are rejected by the platform, and `ci` is a required status check. Workflow: branch off `main` → commit → push → PR → green `ci` → review gate → squash-merge → delete branch.
- Every pull request and every push to `main` runs the `ci` workflow: `nix flake check` → `build + oracle` → `fmt check` → `clippy` → `test`, all through the pinned Nix environment. A green `ci` run is gate evidence a reviewer can demand; it does not replace the review gate.
- A unit lands on `main` only after an adversarial review pass over the exact final tree has cleared; archiving moves a merged change to `openspec/changes/archive/YYYY-MM-DD-<name>/` and syncs its delta into `openspec/specs/`.
- The git repository must stay SHA-1: Nix flakes refuse SHA-256-object repos (NixOS/nix #11561) and conversion is impossible, only recreation.
