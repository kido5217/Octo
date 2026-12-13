# Proposal

## Why

Everything the project guarantees — pinned toolchain, hermetic build, `octo <version>` oracle — is proven only by commands run manually on one machine. Changes land on `main` with no mechanical evidence they pass, and the review gate has no external signal to lean on. GitHub Actions with the Nix-pinned environment turns every PR into a reproducible proof run at zero extra cost (public repo → free Linux runners).

## What Changes

- Add `.github/workflows/ci.yml`: a single workflow triggered on `pull_request` and `push` to `main`, running on `ubuntu-latest`.
- The workflow installs upstream Nix via `cachix/install-nix-action` (all third-party actions pinned to full commit SHAs) and restores the Nix store from GitHub Actions cache via `nix-community/cache-nix-action`, keyed on `flake.lock`.
- The job runs exactly the locally-canonical checks: `nix flake check`; `nix build` + binary oracle; `cargo fmt --check`; clippy (warnings-as-errors, already baked into the `clippy` recipe); the test suite — via `nix develop`.
- Workflow hardening: repository-contents read-only permissions (plus job-scoped `actions: write` solely for cache purging), PR-only concurrency cancellation, docs-only path filter on the PR event only — pushes to `main` are always verified, docs-only PRs are the sole unverified class.
- No application code changes; `flake.nix`/`justfile` unchanged — CI consumes them as-is.

## Capabilities

### New Capabilities
- `continuous-integration`: mechanical, reproducible verification of every change on `main` and on every PR — what CI must prove, with which tools, under which constraints.

### Modified Capabilities

(none — CI consumes the existing `dev-environment` guarantees without changing their requirements)

## Impact

- New file `.github/workflows/ci.yml`; `.github/` created (does not exist yet).
- New dependency: third-party GitHub Actions (`actions/checkout`, `cachix/install-nix-action`, `nix-community/cache-nix-action`), all SHA-pinned; the default token carries repository-contents read plus Actions-cache scope (purge) and nothing more.
- GitHub Actions cache (≤ 10 GB per repository) becomes a project dependency; loss of cache slows CI but cannot break it.
- Follow-ups deliberately out of scope: fmt/clippy/test as extra `flake.checks` derivations; automated `nix flake update` PRs; Cachix; release/deploy workflows.
