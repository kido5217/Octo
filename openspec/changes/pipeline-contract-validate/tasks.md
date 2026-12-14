# Tasks

## 1. Scaffolding and dependencies

- [ ] 1.1 Inside `nix develop`, add `serde = { version = "1", features = ["derive"] }`, `serde_norway = "0.9.42"`, and `clap = { version = "4.6", features = ["derive"] }` to `Cargo.toml`; verify `cargo build` compiles and `Cargo.lock` records all three crates
- [ ] 1.2 Set crane's `cargoHash` in `flake.nix` (build once with `lib.fakeHash`, take the real hash from the mismatch); verify `nix flake check` passes and `nix build && ./result/bin/octo` still prints `octo 0.1.0`
- [ ] 1.3 Create the module skeleton (`model.rs`, `refs.rs`, `scan.rs`, `checks.rs`, `report.rs`) with clap in `main.rs`: version print with no args, `validate` subcommand stub; verify `cargo run` prints the version, `cargo run -- validate` exits 0, and every new file is `git add -N`-tracked

## 2. Contract model — strict parsing (phase 1)

- [ ] 2.1 Define serde types in `model.rs` (`PipelineFile`, `Node`, `Retry`, `Trigger`) with `deny_unknown_fields` at every level, required `nodes` (non-empty) and node `name`, optional `params`/`trigger`/`in`/`out`/`retry`/`secrets`/`runtime`, `params` as a sequence of bare names, `trigger` with only an optional `publish` key, `out:` entries as bare names, `retry` accepting both `count` and `backoff` (no partial form) without interpreting values, `runtime` accepting `process` or omission; verify unit tests accept the IDEA.md anchor-workload file shape (pipeline stem `openstack_usage.yaml`, grammar-valid), a name-only node, and `trigger: {}`, and reject `deps:`, a misspelled `retre:`, a `cron:` trigger key, an `out:` entry written as a mapping, `runtime: container`, a node without `name`, an empty `nodes` list, `params` written as a mapping with defaults, `publish` written as a scalar (rejection names the field, teaching that it is a list), `retry: {count: 3}` missing `backoff`, and `retry: {times: 2}` — each asserting the offending key or field is named
- [ ] 2.2 Hand-write `Deserialize` for `in:` entries (scalar `node.output` string or `from:`/`as:` mapping) in `model.rs`; verify unit tests accept both forms and reject sequence values, number scalars, scalars containing `/` teaching the mapping form, mappings lacking `from:`, and unknown mapping keys — each message naming what was expected; verify a rejection carries the file line/column from serde_norway's `Location`
- [ ] 2.3 Implement `refs.rs`: identifier grammar `[A-Za-z_][A-Za-z0-9_]*`, `node.output` and `pipeline/node.output` reference parsing, edge-name derivation (referenced output name, `as:` override — an `as:` value must itself match the identifier grammar); verify unit tests cover the accept/reject table — `fetch-vms` rejected, `openstack.usage` stem rejected, dotted reference split correctly, `as: fetch-me` rejected, `OCTO_`-prefixed name flagged, `IN`/`OUT` flagged
- [ ] 2.4 Parse errors from phase 1 are collected into the `Violation` stream (`report.rs`) with file, line/column, rule, and hint, keeping all files' errors (no first-fail abort); verify a unit test parses one valid and one invalid file and receives the invalid file's violations with location intact

## 3. Domain checks (phase 2)

- [ ] 3.1 Implement `scan.rs`: sorted depth-1 `*.yaml` discovery in the project root, pipeline name from file stem (grammar-checked), node-directory presence lookup; verify unit tests: root `.yaml` files found, nested `config.yaml` ignored, an empty directory yields the single teachful empty-project violation
- [ ] 3.2 Implement in-pipeline reference resolution and per-node `edge_name` uniqueness in `checks.rs`; verify unit tests: dangling `vms.vm_list` rejected naming consumer node and missing output, unqualified mapping `from: ports.port_list` resolving in-pipeline (with `as:` rename accepted), self-qualified `from:` naming the own file rejected, cross-pipeline `from:` entry passes, implicit `port_list` collision rejected, `as:` rename of the collision passing both cross- and in-pipeline
- [ ] 3.3 Implement within-pipeline cycle detection (DFS, cycle reported with node path) in `checks.rs`; verify unit tests: two-node cycle rejected naming both nodes, diamond accepted
- [ ] 3.4 Implement node-folder existence, cross-pipeline name sharing, and within-pipeline duplicate-name rejection in `checks.rs`; verify unit tests: declared `billing` without `billing/` rejected with the expected path, same node name declared in two pipelines accepted with the folder present, duplicate `vms` within one file rejected naming file and node
- [ ] 3.5 Implement trigger-entry checks in `checks.rs`: qualified `pipeline/node.output` required, unqualified entry rejected teaching the form, self-trigger (own pipeline name) rejected, other-pipeline entry passes on syntax; verify unit tests cover all four cases
- [ ] 3.6 Implement secret/param env-name safety in `checks.rs` (param uniqueness per pipeline, param∩secret overlap, secret uniqueness per node, secret ∉ {IN, OUT}, no `OCTO_` prefix) using `refs.rs` predicates; verify unit tests cover each rule from the spec's scenarios
- [ ] 3.7 Apply the `refs.rs` identifier grammar to typed-model names in `checks.rs` — node, output, param, and secret names, and `as:` values; verify unit tests: a file declaring node `fetch-vms` is rejected naming the identifier and the required grammar, and an invalid output/param/secret/`as:` name each produces its own violation

## 4. Report and CLI

- [ ] 4.1 Implement `report.rs` rendering: every violation as file, location (line:col or node/entry path), rule, message, and a fix hint; deterministic order file → location → rule; verify a unit test runs two files with three violations between them and asserts the exact ordered output
- [ ] 4.2 Wire `main.rs`: `validate` scans cwd, runs phases, renders, exits 0 with no violations / non-zero with any; verify integration test: valid fixture project exits 0 with empty stderr, broken fixture exits 1 listing every violation, and the valid run creates nothing on disk (directory entry set identical before/after)
- [ ] 4.3 Verify the empty-project path end-to-end: `cargo run -- validate` in a `.yaml`-free directory exits non-zero and the message names the expected layout

## 5. Fixture suite and integration gate

- [ ] 5.1 Build the fixture tree under `tests/fixtures/` — a valid two-pipeline project (anchor-workload shape from IDEA.md with node folders: pipeline files `openstack_usage.yaml` and `inventory.yaml`, both grammar-valid stems) and one fixture per violation scenario in both spec deltas — and confirm every fixture is referenced by at least one test; give every node folder a tracked placeholder file (git cannot store empty directories, and the folder-existence check must pass on a fresh CI checkout); verify `cargo test` is green and `git add -N` covered all fixture files (nix sees them)
- [ ] 5.2 Run the repo gate in the Nix dev shell as `ci` does (`nix flake check`; `nix build` + oracle; `nix develop -c cargo fmt --check` — the CI fmt step, since bare `just fmt` rewrites in place and cannot fail; `nix develop -c just clippy`; `nix develop -c just test`), plus two checks beyond CI: `./result/bin/octo validate` behavior against a fixture copied outside the tree, and the version oracle still passing with clap wired (task 1.3); verify all pass

## Workflow follow-up

- PR against `main`, wait for green `ci`, adversarial review gate over the exact final tree, squash-merge, delete branch (per AGENTS.md workflow).
- Archive the change after review requirements are satisfied; sync its deltas into `openspec/specs/` (`pipeline-contract`, `project-validation` become main specs at archive).
