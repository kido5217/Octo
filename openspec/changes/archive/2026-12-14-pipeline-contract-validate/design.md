# Design

## Context

`src/main.rs` is a version print; `Cargo.toml` has zero dependencies. The build oracle is Nix (`nix build && ./result/bin/octo`), the toolchain is pinned via `rust-toolchain.toml` + `flake.lock`, and the flake builds through crane with `cleanCargoSource` — which means every new Rust dependency also requires a crane `cargoHash` in `flake.nix`, and Nix only sees git-tracked files (`git add -N` for new ones). Motivation and scope: see proposal.md; the normative behavior lives in the two spec deltas.

## Goals / Non-Goals

**Goals:**
- A contract model in code that later changes (the runner, triggers, and retry changes) import rather than re-derive.
- Teaching-first validation (D22): every rejection names file, location, rule, and the shape of a correct declaration.
- Deterministic, complete reports: one run surfaces all violations.

**Non-Goals:**
- No execution, no SQLite, no `.octo/` writes (run-state and archive writes belong to runs, which arrive with a later change).
- No cross-pipeline resolution or cross-pipeline publish-trigger cycle detection (D26's project-graph half belongs to the change that builds the project graph; this change ships only the single-file shares: entry syntax and self-trigger rejection).
- No `run.sh` presence/executability checks, no `retry` value semantics beyond schema shape, no `backoff` parsing.

## Decisions

### D-1 YAML crate: `serde_norway` 0.9.42

Checked against crates.io on 2026-12-14: `serde_yaml` 0.9.34+deprecated is officially deprecated (dtolnay's notice, last release 2024-03). Options:

| crate | state (2026-12) | cost/benefit |
|---|---|---|
| `serde_norway` 0.9.42 | drop-in fork of the serde_yaml API; errors carry a `Location` (line/column); last release 2024-12 (dormant) | **chosen**: standard serde derive ergonomics, `deny_unknown_fields` works, error locations feed the teaching format; dormancy is acceptable precisely because the format is frozen, and `Cargo.lock` pins it — revisit only if it goes security-stale |
| `serde_yml` 0.0.13 | carries the `deprecated` keyword on crates.io despite a 2026-05 release; 0.0.x API surface | deprecated and churn risk on every bump; non-standard extensions; rejected |
| `yaml-rust2` 0.13.2 | newest release (2026-11), fully YAML 1.2; README declares "basic maintenance", features routed to its successor `saphyr` | parser-level API; we'd hand-roll the serde layer serde_norway already gives; kept as the escape hatch — closest swap for a frozen format |
| `yaml_serde` 0.10.7 | YAML Organization's official serde_yaml fork (`yaml/yaml-serde`), created 2026-01, releases through 2026-08 | the live org-blessed successor, but its 0.10.x line is young and moving; for a format we intend to freeze, serde_norway's settled 0.9 API + `Cargo.lock` pin wins — revisit if serde_norway ever goes security-stale |

(`oneyaml` is the non-fork path in the same space — a fresh implementation with configurable schema versions; heavier than this need.)

serde_norway inherits the serde_yaml codebase's scalar resolution — close to the YAML 1.2 Core schema (`yes`/`no`/`on`/`off` stay strings), verified 2026-12-14 against the oneyaml article "The YAML Norway problem" (recursiveai.org, 2026-10-26), whose differential harness runs `serde_norway 0.9.42` beside `serde_yaml_ng 0.10.0` and shows `country="no"` as a string. That keeps the identifier grammar honest: no identifier is silently typed out of its string form by 1.1 boolean rules.

### D-2 CLI: `clap` 4.6.x with derive

`clap` 4.6.10 (crates.io, 2026-11). One `validate` subcommand now; the remaining v1 surface (`run`, `runs`, `logs`, `retry`, D22's five commands) lands as added subcommands without structural change. Alternative (hand-rolled `std::env::args`): rejected — the surface grows immediately, and help text is part of teaching.

### D-3 Two-phase validation: strict typed parse → domain checks

Phase 1 (per file): YAML text → typed `PipelineFile` via serde with `deny_unknown_fields` at every level; `in:` entries are the one hand-written `Deserialize` because they are scalar-or-mapping (scalar = unqualified `node.output` only, a `/` in a scalar is rejected teaching the mapping form; mapping = `from:`/`as:`). An `#[serde(untagged)]` enum was rejected for that union: its failure message is the contentless "data did not match any variant" (serde-rs/serde#2157, closed 2023 with the message unchanged; tracking issue #3083 still open as of 2026-12-14) — exactly the anti-teaching a manual impl replaces with "expected a node.output string or a mapping with from/as".
Phase 2 (typed model): reference resolution, edge-name uniqueness, cycle detection, folder existence, trigger rules, name-safety rules. Each check is a free function `&Project -> Vec<Violation>` — independently unit-testable.

### D-4 One error model, sorted and complete

`Violation { file, location: Option<(line, col)>, context (node/entry path), rule, message, hint }`. Phase-1 parse errors enter the same stream with serde_norway's line/column. The reporter prints all violations sorted by file, then location, then rule, and `main` exits 1 if nonempty, 0 otherwise (spec: complete reporting, exit contract). No fail-fast, no severity tiers in v1.

### D-5 Module layout

```
src/main.rs        clap wiring, exit codes
src/model.rs       PipelineFile / Node / InputEntry / Trigger serde types
src/refs.rs        reference grammar: node.output, pipeline/node.output, edge names
src/scan.rs        depth-1 *.yaml discovery, node-folder existence
src/checks.rs      phase-2 domain checks (pure, collected)
src/report.rs      Violation, deterministic rendering, teaching format
```

### D-6 Node identity is the folder

Node name → `project_root/<name>/` directory (D4). "Names unique per project" (D19) is then structural: one name can only ever mean one folder, and two pipelines declaring `vms` share it; only within-file duplicates are a violation. Per-pipeline `out:` declarations are views onto that shared folder; whether one folder's code can satisfy different declarations is an execution-time question owned by the executor's change.

### D-7 Cycle detection is per-pipeline DFS

Producer→consumer edges from wiring; DFS reporting the node path of the first cycle per component. Cross-pipeline publish-trigger cycles need the project graph — deliberately not built here (the change that builds the project graph owns it); the only cross-structure rule this change enforces is self-trigger rejection, which needs nothing beyond the file's own name.

### D-8 Naming rules centralized in `refs.rs`

The identifier grammar `[A-Za-z_][A-Za-z0-9_]*` (node/output/param/secret/pipeline-name) and the env-safety predicates (secret ∉ {IN, OUT}, no `OCTO_` prefix, param/secret overlap) live in one module so the later runner injects env using the same helpers validate checked — one place where the frozen node runtime contract and the schema meet.

### D-9 Nix integration for new dependencies

Add deps → update `Cargo.lock` → `nix flake check`. New files get `git add -N` immediately (Nix only sees tracked paths). `flake.lock` unchanged.

Correction found during implementation (2026-12-14): the pinned crane (rev `5b11710`, 2026-12-01) **has no `cargoHash` argument** on `buildPackage` — it vendors from `Cargo.lock` directly, fetching each registry crate with `fetchurl { sha256 = <lock checksum>; }` (`lib/downloadCargoPackage.nix`) and building with `cargo build --locked`. Dependency integrity is pinned by the `Cargo.lock` checksums (which is why `Cargo.lock` stays committed); a `cargoHash` passed in is silently dropped into the derivation env. The "build once with `lib.fakeHash`" procedure in the original task text is obsolete for this crane revision.

## Risks / Trade-offs

- **serde_norway is dormant (last release 2024-12)** → pinned by `Cargo.lock`; parse/format concerns are confined to phase 1, so the yaml-rust2 escape hatch is a localized swap; a security-stale fork triggers that swap, not a format change.
- **Error quality depends on a hand-written union deserializer** (the fiddly part) → the union has exactly two shapes; its unit tests enumerate all rejection inputs (sequence, number, map-without-from, unknown map key).
- **Depth-1-only glob ignores `*.yml`** → matches the spec and keeps the empty-project error teachful ("pipeline files are `*.yaml` at the project root"); supporting `.yml` later is additive.
- **Folder existence as the only node check** makes `validate` green for a folder with no runnable entrypoint → accepted: entrypoint semantics belong to the executor's change (spec: existence only).
- **Two-phase parsing means YAML structure errors mask domain errors in the same file** → standard trade-off; within one file this is unavoidable and the message stream stays complete across files.

## Migration Plan

Purely additive — one subcommand, new modules, three dependencies. Rollback = revert the commit; nothing persists.

## Open Questions

- Exact error rendering punctuation and whether each violation carries a stable rule id (`E-deps-key` style) for tests to match — settle during implementation; tests can match on rule names either way.
- Whether `octo validate` grows a `--format json` later — no v1 consumer; revisit with explore mode.
