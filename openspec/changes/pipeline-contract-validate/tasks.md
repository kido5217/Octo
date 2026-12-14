# Tasks

## 1. Scaffolding and dependencies

- [x] 1.1 Inside `nix develop`, add `serde = { version = "1", features = ["derive"] }`, `serde_norway = "0.9.42"`, and `clap = { version = "4.6", features = ["derive"] }` to `Cargo.toml`; verify `cargo build` compiles and `Cargo.lock` records all three crates
- [x] 1.2 ~~Set crane's `cargoHash`~~ — obsolete for the pinned crane (rev `5b11710`): `buildPackage` has no `cargoHash`; it vendors via `Cargo.lock` checksums (`fetchurl` per crate, `cargo build --locked`). Verified without it: `nix flake check` passes and `nix build && ./result/bin/octo` prints `octo 0.1.0` (design.md D-9 corrected)
- [x] 1.3 Created the module skeleton (`model.rs`, `refs.rs`, `scan.rs`, `checks.rs`, `report.rs`, `testutil.rs`) with clap in `main.rs`: version print with no args, `validate` subcommand; all files `git add -N`-tracked

## 2. Contract model — strict parsing (phase 1)

- [x] 2.1 Defined serde types in `model.rs` (`PipelineFile`, `Node`, `Retry`, `Trigger`) with `deny_unknown_fields` at every level, required `nodes` (non-empty) and node `name`, optional `params`/`trigger`/`in`/`out`/`retry`/`secrets`/`runtime` (null means empty/absent on every optional list), `params` as a sequence of bare names, `trigger` with only an optional `publish` key, `out:` entries as bare names, `retry` both-or-absent without interpreting values, `runtime` process-only: `process` or omission accepted, **any other value rejected** as reserved-but-unimplemented (spec "Runtime key reserved with process-only value", D18/D10 — an interim implementation wrongly accepted `docker` as a "reserved value" and even cited a nonexistent spec line; caught in adversarial review round 1 and reverted, `runtime: docker` and `runtime: container` both rejected by test); unit tests accept the IDEA.md anchor-workload shape, a name-only node, and `trigger: {}`, and reject `deps:`, `retre:`, `cron:`, mapping `out:` entries, `runtime: container`/`docker`, nameless nodes, empty `nodes`, mapping `params`, scalar `publish` (teaches listhood), `{count: 3}`, `{times: 2}` — each naming the offender; duplicate YAML keys classify as `duplicate-key` (serde's "duplicate field"/"duplicate entry" wordings), never as a syntax error with a false hint
- [x] 2.2 Hand-wrote `Deserialize` for `in:` entries (scalar or `from:`/`as:` mapping) in `model.rs`; unit tests accept both forms and reject sequences, numbers, slash scalars (teaches the mapping form), missing `from:`, unknown keys — and a rejection carries file line/column via serde_norway's `Location` (marks survive into custom-deserializer errors; `untagged` was rejected per serde-rs/serde#2157/#3083)
- [x] 2.3 Implemented `refs.rs`: grammar `[A-Za-z_][A-Za-z0-9_]*`, reference parsing, edge-name derivation; unit tests cover the full accept/reject table (`fetch-vms`, dotted stem, dotted split, `as: fetch-me`, `OCTO_`, `IN`/`OUT`)
- [x] 2.4 Phase-1 parse errors stream into `Violation` (file, line:col, rule, hint); a unit test parses one valid + one invalid file and gets the invalid file's violations with location intact; no first-fail abort

## 3. Domain checks (phase 2)

- [x] 3.1 Implemented `scan.rs`: sorted depth-1 `*.yaml` discovery, stem-name grammar check, node-folder lookup; unit tests: root files found, nested YAML ignored, empty directory yields the single teachful empty-project violation
- [x] 3.2 Implemented in-pipeline resolution and per-node `edge_name` uniqueness; unit tests: dangling ref names consumer + missing output, unqualified mapping `from:` resolves, self-qualified `from:` rejected, cross-pipeline passes on syntax, implicit collision rejected, `as:` fixes it cross- and in-pipeline
- [x] 3.3 Implemented within-pipeline cycle detection (iterative DFS, cycle reported with node path); unit tests: two-node cycle names both, diamond accepted, self-edge is a cycle
- [x] 3.4 Implemented node-folder existence and within-file duplicate rejection; unit tests: `billing` without `billing/` rejected with expected path, shared node across pipelines accepted, duplicate within one file rejected. Note: a grammar-invalid node with no folder gets **both** violations (integration-test-enforced; the folder really is missing too)
- [x] 3.5 Implemented trigger-entry checks; unit tests cover all four cases (qualified required, unqualified teaches, self-trigger rejected, external passes)
- [x] 3.6 Implemented secret/param env-name safety via `refs.rs` predicates; unit tests cover each spec scenario (param uniqueness, param∩secret, secret uniqueness, `IN`/`OUT`, `OCTO_`)
- [x] 3.7 Applied the grammar to typed-model names (node, output, param, secret, `as:`); unit tests: `fetch-vms` rejected naming grammar; each invalid name gets its own violation

## 4. Report and CLI

- [x] 4.1 Implemented `report.rs`: violation lines with file/location/rule/message/hint, deterministic order file → location → rule, closing complete-count line (`N violations`); unit tests assert ordered rendering, rule tie-break, context/hint lines, and the count
- [x] 4.2 Wired `main.rs`: `validate` scans cwd, runs both phases, renders, exits 0/1; integration tests: valid fixture exits 0 with empty stderr, broken fixture exits 1 listing every violation, clean run changes no directory entries
- [x] 4.3 Empty-project end-to-end: exits 1, message names the expected layout and the scanned root

## 5. Fixture suite and integration gate

- [x] 5.1 Checked in `tests/fixtures/openstack_usage/` — IDEA.md's canonical example pipeline byte-faithfully (`params: [month]`, the `retry`, `secrets: [OS_TOKEN]`, the cross-pipeline `as:` rename; node folders `vms`, `ports`, `billing`), plus the `inventory` pipeline reusing shared node folders per D19, with tracked `.gitkeep` placeholders — and made the integration tests copy it, so every integration path runs the checkout's bytes. Per-violation-scenario fixtures live in unit tests (each spec scenario is asserted at the layer that rejects it, per the phase-1/phase-2 layering reviewers upheld in PR #9), not as one directory per violation
- [x] 5.2 Repo gate in the dev shell, as `ci` runs it: `nix flake check` ✓; `nix build` + oracle `octo 0.1.0` ✓; `cargo fmt --check` ✓; `cargo clippy --all-targets -- -D warnings` ✓; `cargo test` 90/90 ✓ (80 unit + 10 integration, measured at the final tree). Beyond CI: `./result/bin/octo validate` against a fixture copy outside the tree exits 0 clean ✓; version oracle passes with clap wired ✓

## Workflow follow-up

- PR against `main`, wait for green `ci`, adversarial review gate over the exact final tree, squash-merge, delete branch (per AGENTS.md workflow).
- **Squash-merge message:** tell the flake story as c73c8ac records it (the source handed to crane keeps `tests/**`); do NOT repeat f9c237f's message claim of "dropping cargoHash from flake.nix" — flake.nix never contained a `cargoHash` in any commit.
- Archive the change after review requirements are satisfied; sync its deltas into `openspec/specs/` (`pipeline-contract`, `project-validation` become main specs at archive).
