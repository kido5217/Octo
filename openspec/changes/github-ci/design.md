# Design

## Context

See proposal.md — Why. Current state: no `.github/` exists; all verification is manual on the author's NixOS host; the repo is public (free Linux runners); the dev environment (merged change `2026-12-13-nix-dev-env`) already exposes everything CI needs as `nix flake check` / `nix build` / `just` recipes. Constraints: upstream Nix only (the local host runs upstream 2.35.x); AGENTS.md pins toolchain discipline (deliberate per-input lockfile bumps); public repo must not hand write access to third-party code.

## Goals / Non-Goals

**Goals**
- One workflow file; CI runs the same commands AGENTS.md names — no parallel toolchain story to drift.
- Warm runs materially faster than cold via store caching; cold runs still green.
- Third-party action supply chain pinned and reviewable.

**Non-Goals**
- Release/deploy automation, coverage, multi-OS matrices, self-hosted runners.
- fmt/clippy/test as additional `flake.checks` derivations (upgrade path once a real test suite exists — crane `cargoClippy`/`cargoFmt` helpers, j-brn/nix-rust-template pattern).
- Automated `nix flake update` PRs (conflicts with AGENTS.md's deliberate-bump discipline until pins actually age; revisit as a proposal-only bot).
- Branch protection enabling "required checks" (outward-facing settings change — listed as an open question, not silently flipped).

## Decisions

### D1 — Installer: `cachix/install-nix-action` (upstream Nix)
Determinate's installer **stopped installing upstream Nix on Jan 1 2026** (Graham Christensen, 2025-09-10: "Determinate Nix Installer will only install Determinate Nix no sooner than January 1, 2026") — using it today silently swaps in the proprietary Determinate Nix fork, diverging from the host's upstream 2.35.6 and from every spec scenario verified against it. `install-nix-action` gives multi-user + sandboxed upstream installs in ~4 s on Linux and is the pairing the cache actions document. Runner-preinstalled Nix rejected (old, single-user, untrusted user → GitHub rate-limits on fetchers).

### D2 — Cache: `cache-nix-action` on GitHub Actions cache, keyed on the lockfile
A Nov 2025 empirical comparison of the three cache actions (cachix-action / cache-nix-action / magic-nix-cache-action) put `cache-nix-action` first for off-`cache.nixos.org` store paths (~50% cut) — exactly our case (`rust-bin` toolchains aren't upstream-served). It needs no external account (unlike Cachix) and doesn't presuppose the rejected installer (unlike magic-nix-cache). Key design — the spec's invalidation requirement lands here:
- `primary-key: nix-store-{os}-{hashFiles('flake.lock')}` → any lockfile change forces a fresh bucket (cold, never stale).
- `restore-prefixes-first-match: nix-store-{os}-` → recent prior run seeds the bucket when the lockfile moved.
- `gc-max-store-size` ≈ 7 GB to stay inside the 10 GB private/public budget; `purge` on.
Cache correctness property (spec R4): deleting the entire cache must leave CI green — CI never *restores* anything the build doesn't re-derive.

### D3 — Job shape: mirror the local contract, name the steps
Single `ci` job, `ubuntu-latest`:
1. `actions/checkout` (SHA-pinned)
2. `install-nix-action` (SHA-pinned)
3. `cache-nix-action` (SHA-pinned)
4. `nix flake check`
5. `nix build` + `./result/bin/octo` oracle asserted against `octo <version>` (version read from `Cargo.toml`, not hardcoded, so a version bump can't silently age the oracle)
6. `nix develop -c just clippy`
7. `nix develop -c just test`
Steps are separate (not one script) so GitHub's per-step UI *is* the spec's per-step verdict. `just build`/`run`/`clean` are not repeated — the Nix build + oracle already covers them; the formatting gate is `cargo fmt --check` as its own step (`just fmt` is a mutator, not a check), which catches what clippy misses.

### D4 — Least privilege and pinning
`permissions: contents: read` at workflow level (GitHub's own hardening guidance; nothing here pushes or comments). All third-party actions pinned to full 40-char commit SHAs — resolved at implementation time from the actions' repos via `gh api`, recorded in the workflow comment (`# vX.Y.Z`) so `dependabot`/future bumps stay legible. No repository secrets are referenced anywhere in the workflow.

### D5 — Triggers, concurrency, path filter
`on: pull_request` + `on: push: branches: [main]` (never push-on-PR-branches too — doubles minutes per commit with zero new information). `concurrency: ci-${{ github.ref }}` + `cancel-in-progress: true` (PRs: only head matters; main runs never cancelled). `paths-ignore: ['**.md', 'LICENSE', 'docs/**']` — docs-only PRs skip Nix minutes; `main` pushes keep the filter off so history always proves the tree (branch-push symmetry is the cheaper guarantee, so the filter applies to PRs only via `if:` guard? Decision: keep it simple — `paths-ignore` on both events; a docs-only merge to main is proven by the PR run that preceded every merge in this repo's flow).

### D6 — Validation chain for the workflow itself
`actionlint` run locally in the dev shell (add to the tool set? No — run ad-hoc `nix run github:rhysd/actionlint`, keeping the devShell promise untouched); `nix flake check` green locally first; then the live PR run *is* the acceptance test (first run necessarily exercises the cold-cache path — that's the spec R4 scenario for free).

## Risks / Trade-offs

- **SHA pinning goes stale silently** — no auto-bots by design; pin versions in comments make `gh api` re-resolution a one-line audit.
- **Actions-cache 10 GB budget** shared with any future caching; `gc-max-store-size` + purge keep CI alone well under it.
- **Runner Nix ≠ host Nix version**: the action installs current upstream stable, host is 2.35.6 — flakes/lockfile semantics are the contract, not the nix binary; flake.lock is version-agnostic within that range. Accepted; noted for the record.
- **First-run fragility**: the workflow's own first execution is its test — mitigated by actionlint + the fact that every failure mode is "red CI", never corruption.

## Open Questions

- Make `ci` a **required check** on `main` via branch protection (admin settings, outward-facing)? Recommended yes after the first green run; needs explicit go-ahead.
