# Tasks

## 1. Resolve and author

- [ ] 1.1 Resolve current release tags AND full 40-char commit SHAs for the three third-party actions — `actions/checkout`, `cachix/install-nix-action`, `DeterminateSystems/cache-nix-action` — via `gh api repos/<owner>/<repo>/git/ref/tags/<tag>`; record the tag+SHA pairs for embedding as workflow comments. Verify: three tag/SHA pairs printed and each SHA starts the tag commit (`gh api repos/<owner>/<repo>/commits/<sha>` matches tag).
- [ ] 1.2 Write `.github/workflows/ci.yml` per design D3–D5: triggers (`pull_request` + `push: [main]`), workflow-level `permissions: contents: read`, concurrency group with PR-only cancel-in-progress, `paths-ignore` for docs, the three SHA-pinned action steps (checkout, install-nix-action, cache-nix-action keyed per D2) followed by the canonical command steps (`nix flake check`, build + oracle asserted against the `Cargo.toml` version, `nix develop -c cargo fmt --check`, `nix develop -c just clippy` with `-D warnings`, `nix develop -c just test`). Verify: `nix run github:rhysd/actionlint -- .github/workflows/ci.yml` exits 0 and the file contains no mutable (`@vN`) third-party action refs.

## 2. Prove it green

- [ ] 2.1 Simulate the job steps locally in order (`nix flake check`; `nix build` + oracle assert; `cargo fmt --check`; `just clippy`; `just test`). Verify: every step exits 0 and the oracle comparison output shows the matched `octo <version>` string.
- [ ] 2.2 Commit on a `ci/` branch, push, open the PR — the first run executes the cold-cache path (spec R4 scenario for free). Watch with `gh pr checks --watch`. Verify: run green, run log shows the cache *saved* at job end, each step visible separately in the job UI (spec R1 per-step verdict).
- [ ] 2.3 Push a trivial second commit to the PR (comment-only workflow edit) to exercise warm restore. Verify: run log shows a cache *hit* on the `flake.lock`-keyed primary key, and the warm run's total duration is below the cold run's.

## 3. Closeout

- [ ] 3.1 Add a CI line to `AGENTS.md` (Workflow section): every PR and `main` push runs the canonical checks; CI green is part of the gate evidence a reviewer can demand. Verify: file reads consistently with the live workflow (step names match).
- [ ] 3.2 Report the branch-protection open question (design.md — required check on `main`) to the user with the observed cold/warm durations; take no settings action without explicit approval. Verify: durations reported from the two real runs.
