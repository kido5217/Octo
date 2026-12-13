# Design

## Context

See proposal.md — Why. Current state: no `.github/` exists; all verification is manual on the author's NixOS host; the repo is public (free Linux runners); the dev environment (merged change `2026-12-13-nix-dev-env`) already exposes everything CI needs as `nix flake check` / `nix build` / `just` recipes. Constraints: upstream Nix only (the local host runs upstream 2.35.6); AGENTS.md pins toolchain discipline (deliberate per-input lockfile bumps); the repo's real history includes docs-only **direct-to-main** closeout commits (`867e691`, `896573a`) — CI must verify those too; public repo must not hand write access to third-party code.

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
Determinate's installer **stopped installing upstream Nix on Jan 1 2026** (Graham Christensen, 2025-09-10: "Determinate Nix Installer will only install Determinate Nix no sooner than January 1, 2026") — using it today silently swaps in their commercially distributed fork of Nix, diverging from the host's upstream 2.35.6 and from every spec scenario verified against it. `install-nix-action` gives multi-user + sandboxed upstream installs in ~4 s on Linux and is documented as compatible by the cache action we pair it with. Runner-preinstalled Nix rejected (old, single-user, untrusted user → GitHub rate-limits on fetchers).

### D2 — Cache: `nix-community/cache-nix-action` on GitHub Actions cache, keyed on the lockfile
A single community benchmark (zenn.dev, Nov 2025) ranked the three store-cache actions and put `cache-nix-action` first in both regimes it measured, cutting job time ~10% (official-cache-only workload) to ~50% (many off-`cache.nixos.org` paths); which regime Octo lands in — nixpkgs-cached closure, zero crate deps, small crane output, plus fixed-output toolchain downloads CI must produce itself — was not benchmarked, so treat the saving as *expected, unquantified*. It needs no external account (unlike Cachix) and doesn't presuppose the rejected installer (unlike magic-nix-cache). Vendor note: `cache-nix-action` is **community-owned (`nix-community`)**, vendor-neutral, and lists `cachix/install-nix-action` among compatible installers — recommending it while rejecting Determinate's installer is coherent; its former `DeterminateSystems` home 404s. Key design — the spec's save-bucket requirement lands here:
- `primary-key: nix-store-{os}-{hashFiles('flake.lock')}` → any lockfile change forces a fresh save bucket (never saved stale).
- `restore-prefixes-first-match: nix-store-{os}-` → a recent prior bucket *seeds* evaluation speed on a lockfile change; restored paths are pure speedup, never correctness (spec R4). Visibility reality (GitHub cache-access rules, verified in live runs): caches saved by a `pull_request` run are scoped to re-runs of THAT pull request — cross-PR seeding only comes from base-branch caches, so the first `push:main` run after each merge starts cold and then publishes `main`-visible caches that later PRs targeting `main` restore.
- `gc-max-store-size` ≈ 7 GiB bounds **one saved cache** (the 10 GB allowance is cumulative per repository, with GitHub LRU eviction above it). GC runs only in the post phase before saving — never mid-build. `purge` is deliberately OFF: purging needs the `actions` permission at `write`, which GitHub documents as the **whole Actions API** (cancel/disable runs, delete artifacts — not cache-scoped), and its gain is anyway bounded to caches under the current `GITHUB_REF` (README). Budget discipline is GitHub's eviction plus `gc-max-store-size`; the workflow asks for no Actions-API write at all.
Correctness property (spec R4): deleting the entire cache must leave CI green — CI never *requires* anything the build doesn't re-derive.

### D3 — Job shape: the canonical step list
Single `ci` job, `ubuntu-latest`. **This numbered list is the canonical step list** — tasks and the future AGENTS.md line reference these step names, nothing else:
1. `checkout` — `actions/checkout` (SHA-pinned)
2. `install nix` — `cachix/install-nix-action` (SHA-pinned)
3. `restore nix store cache` — `nix-community/cache-nix-action` (SHA-pinned), keys per D2
4. `nix flake check`
5. `build + oracle` — `nix build`, then `./result/bin/octo` compared against `octo <version>` composed from `Cargo.toml` (version never hardcoded); for the R2 evidence, `nix develop -c rustc --version` and `nix develop -c sh -c 'command -v rustc'` printed (`command` is a shell builtin — `-c command` can't exec it; note the shell wrapper) — **Nix-shell-wrapped, never bare `rustc`**: runners preinstall Rust (ubuntu-24.04 ships 1.100.1), and an unwrapped call would print runner-toolchain evidence that silently falsifies R2
6. `fmt check` — `nix develop -c cargo fmt --check` (`just fmt` is a mutator, not a check)
7. `clippy` — `nix develop -c just clippy` (the recipe already carries `-- -D warnings`; the parameterless recipe takes no appended args — appending any is a hard error)
8. `test` — `nix develop -c just test`
Steps stay separate (not one script) so GitHub's per-step UI *is* the spec's per-step verdict. `just build`/`run`/`clean` are not repeated — the Nix build + oracle already covers them.

### D4 — Least privilege and pinning
`permissions: contents: read` at workflow level, and **nothing else** (GitHub's own hardening guidance; nothing here pushes, comments, or touches the Actions API — cache purging was rejected in D2 precisely to keep this absolute). All third-party actions pinned to full 40-char commit SHAs — resolved at implementation time from the actions' repos via `gh api`, recorded in the workflow comment (`# vX.Y.Z`) so a re-resolution audit stays legible. No repository secrets are referenced anywhere in the workflow.

### D5 — Triggers, concurrency, path filter
- Triggers: `on: pull_request` + `on: push: branches: [main]` — never push on PR branches too (doubles minutes per commit, zero new information).
- `paths-ignore: ['**.md', 'LICENSE', 'docs/**']` applies **to the `pull_request` event only** (per-event `paths-ignore` is native workflow-syntax) — docs-only PRs are thereby the one class of change CI does not verify, and spec R1 is scoped to say exactly that. Pushes to `main` run unfiltered: the repo's established closeout pattern ships docs-only commits directly to `main` (`867e691`, `896573a`), and spec R1 promises every such push a run — the cheap minutes are the honest price.
- Concurrency: group `ci-${{ github.ref }}`, `cancel-in-progress: ${{ github.event_name == 'pull_request' }}` — only PR runs are superseded-and-cancelled; a `main` run is never killed mid-flight (this repo pushes to `main` in bursts).

### D6 — Validation chain for the workflow itself
`actionlint` run ad-hoc via `nix run nixpkgs#actionlint` (present in nixpkgs; `rhysd/actionlint` ships **no flake**, so `github:` syntax cannot work) — ad-hoc keeps the devShell promise untouched; `nix flake check` green locally first; then the live PR run *is* the acceptance test (first run necessarily exercises the cold-cache path — that's the spec R4 scenario for free).

## Risks / Trade-offs

- **SHA pinning goes stale silently** — no auto-bots by design; pin versions in comments make `gh api` re-resolution a one-line audit.
- **Actions-cache budget** — the 10 GB allowance is cumulative per repository (GitHub LRU-evicts above it); `gc-max-store-size` bounds only a single saved cache. CI alone should sit well under budget; any future cache user shares it, and GitHub's eviction — not our workflow — is the global bound.
- **Runner Nix ≠ host Nix version**: the action installs current upstream stable, host is 2.35.6 — flakes/lockfile semantics are the contract, not the nix binary; `flake.lock` is version-agnostic within that range. Accepted; noted for the record.
- **First-run fragility**: the workflow's own first execution is its test — mitigated by actionlint and the fact that every failure mode is "red CI", never corruption.
- **Cache saving is post-job best-effort** — a cancelled or failed run may save nothing; correctness never depends on it (R4), only on the next run paying cold price.

## Open Questions

- Make `ci` a **required check** on `main` via branch protection (admin settings, outward-facing)? Recommended yes after the first green run; needs explicit go-ahead. Interaction to carry into that decision: a required status check + `paths-ignore` on `pull_request` leaves path-filtered PRs with no `ci` run and therefore **unmergeable** (documented GitHub trap, e.g. newsboat#3399). If the required check goes on, drop the PR `paths-ignore` — merge friction costs more than the minutes it saves.
