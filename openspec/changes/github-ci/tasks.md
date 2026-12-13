# Tasks

## 1. Resolve and author

- [ ] 1.1 Resolve current release tags AND full 40-char commit SHAs for the three third-party actions — `actions/checkout`, `cachix/install-nix-action`, `nix-community/cache-nix-action` — via `gh api repos/<owner>/<repo>/git/ref/tags/<tag>`; if the ref's `object.type` is `tag` (annotated tag), dereference through `gh api repos/<owner>/<repo>/git/tags/<object_sha>` to the commit. Record tag+SHA pairs for embedding as workflow comments. Verify: three tag/SHA pairs where `gh api repos/<owner>/<repo>/commits/<sha>` resolves and the tag points (directly or dereferenced) at that SHA.
- [ ] 1.2 Write `.github/workflows/ci.yml` implementing design D3 steps 1–8 under D4/D5 hardening: triggers (`pull_request` + `push: [main]`), workflow-level `permissions: contents: read`, `concurrency` group with `cancel-in-progress: ${{ github.event_name == 'pull_request' }}`, `paths-ignore` on the `pull_request` event ONLY, the three SHA-pinned action steps, then the command steps — oracle version composed from `Cargo.toml`, clippy via plain `just clippy` (no appended args; the recipe already carries `-D warnings`). Verify: `nix run nixpkgs#actionlint -- .github/workflows/ci.yml` exits 0 and `grep -nE 'uses: .*@[^0-9a-f]{40}' .github/workflows/ci.yml` finds no mutable third-party refs.

## 2. Prove it green

- [ ] 2.1 Simulate design-D3 steps 4–8 locally in order (`nix flake check`; `nix build` + oracle assert + `rustc --version` and store path printed; `cargo fmt --check`; `just clippy`; `just test`). Verify: every step exits 0; the oracle comparison shows the matched `octo <version>` string; the printed `rustc` version/store path equal the pinned toolchain.
- [ ] 2.2 Commit on a `ci/` branch, push, open the PR — the first run executes the cold-cache path (spec R4 scenario for free); watch with `gh pr checks --watch`. Verify: run green, run log shows the cache *saved* under a key containing the `flake.lock` hash, each canonical step visible separately in the job UI (spec R1 per-step verdict).
- [ ] 2.3 Push a trivial second commit to the PR (comment-only workflow edit) to exercise warm restore. Verify: run log shows a cache *hit* on the `flake.lock`-keyed primary key (hard check); record cold vs warm durations as an observation, not a gate (runner variance).
- [ ] 2.4 Prove save-bucket isolation (spec R4 scenario 2): on a throwaway branch off the PR branch — never merged — commit a real one-input lockfile change (`nix flake update nixpkgs`, the same per-input bump discipline AGENTS.md prescribes) and open a draft PR. Verify: the run's primary key differs from task 2.3's, the save lands under that new key, the run is green treating the prefix-restored store as pure speedup; then close the draft PR and delete the branch.

## 3. Closeout

- [ ] 3.1 Add a CI line to `AGENTS.md` (Workflow section): every PR and every push to `main` runs the canonical checks; CI green is part of the gate evidence a reviewer can demand. Verify: the line's step names match the design D3 canonical list AND the live workflow's step names (all three agree).
- [ ] 3.2 Report the branch-protection open question (design.md Open Questions — required check, and its `paths-ignore` unmergeable-PR trap) to the user with the observed cold/warm durations; take no settings action without explicit approval. Verify: durations reported from the two real runs.
