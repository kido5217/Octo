# Proposal

## Why

The engine is a hello-world binary, yet every planned slice (runner, artifact store, triggers) consumes a pipeline contract that exists only as prose in IDEA.md. This change turns that contract into an executable model — schema, naming, wiring, trigger rules — and ships the first CLI surface that enforces it, `octo validate`, following IDEA.md's stated engine sequencing (contract spec → runner → execution → triggers) and its mandate that validate errors carry the learning (D22).

## What Changes

- `octo validate` joins the CLI: scans the project (depth-1 `*.yaml` in the current directory), parses every pipeline file strictly, and reports all contract violations with teaching messages. Read-only; works before any `.octo/` state exists.
- New in-tree contract model: pipeline files, params, nodes, inputs/outputs, triggers, and the derived edge graph become typed Rust structures that later changes (run, retry, triggers) import instead of re-deriving.
- Validation checks: strict schema (unknown fields rejected), identifier grammar, `in:`/`out:` wiring resolution and `edge_name` uniqueness, within-pipeline cycle rejection, node-name uniqueness (D19 — structural via node folders named by node; only within-file duplicates are reported), trigger-entry syntax and self-trigger rejection (D26's single-file share), declared-secrets/params name-collision rules, and node-folder existence.
- Cross-pipeline *semantics* (whether `from:`/`publish:` references resolve, cross-pipeline publish-trigger cycles) are explicitly **out** — the change that builds the project graph owns them.
- New dependencies: `serde` plus a YAML parser and a CLI argument parser (exact crates pinned in design.md). No state, no SQLite, no execution.

## Capabilities

### New Capabilities

- `pipeline-contract`: what a well-formed pipeline file is — project layout discovery, file schema and strictness rules, identifier grammar, wiring and edge-name semantics, trigger entry rules, and the uniqueness/collision invariants that make the wiring an unambiguous graph (D5, D18, D19).
- `project-validation`: the `octo validate` command's behavior — project scanning, read-only operation, complete error reporting (all violations, not first-fail), teaching error format, and exit-status contract (D22).

### Modified Capabilities

None. `dev-environment` and `continuous-integration` requirements are unchanged.

## Impact

- `src/`: CLI argument parsing replaces the bare `main.rs`; new modules for the contract model, parsing, and validation.
- `Cargo.toml`: three dependency additions (`serde`, `serde_norway`, `clap`) — all must build under the pinned Nix toolchain (edition 2024) and pass clippy.
- Test fixtures: example pipeline projects under `tests/`, including the anchor-workload shape from IDEA.md.
- No database, no `.octo/`, no node execution — those arrive with later changes per IDEA.md's sequencing.
