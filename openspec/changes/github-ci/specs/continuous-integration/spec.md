# Spec Delta

## Purpose

Defines the mechanical verification the project owes every change: what the CI pipeline must prove, with what environment identity, and under which security and reliability constraints.

## ADDED Requirements

### Requirement: Every change is mechanically verified
The project SHALL run its verification pipeline on every pull request and on every push to `main`, and the run SHALL fail when any verification step fails.

#### Scenario: PR receives a verdict
- WHEN a pull request is opened or updated
- THEN a pipeline run executes against the PR head and reports success or failure per step

#### Scenario: Failing check blocks the run
- WHEN any verification step exits non-zero on the PR head
- THEN the run is marked failed

### Requirement: CI verifies through the pinned environment
The pipeline SHALL execute through the repository's pinned Nix environment (`flake.lock` + `rust-toolchain.toml`) and SHALL NOT depend on any toolchain preinstalled on the runner.

#### Scenario: Same compiler as a clean local checkout
- WHEN the pipeline evaluates the flake
- THEN `rustc` resolves to the version pinned by `rust-toolchain.toml` + `flake.lock`, matching a clean local checkout

### Requirement: Verification proves the canonical checks
The pipeline SHALL execute, in order: the flake's own checks, the package build plus the binary oracle (binary prints `octo <version>` and exits 0), clippy over the workspace, and the test suite.

#### Scenario: Green run proves all four
- WHEN a pipeline run succeeds
- THEN flake checks passed, the built binary satisfied the oracle, clippy exited clean, and the test suite executed with exit 0

### Requirement: Cache is advisory, never load-bearing
Pipeline correctness SHALL NOT depend on any cache: a cold or missing cache MUST NOT fail a run, and restored state MUST be invalidated when `flake.lock` changes.

#### Scenario: Cold cache run still passes
- WHEN the pipeline runs with no restorable cache
- THEN the run completes successfully with only longer duration

#### Scenario: Lockfile change invalidates restored toolchain
- WHEN a change modifies `flake.lock`
- THEN the run does not reuse a cache keyed on the previous lockfile for toolchain paths

### Requirement: Pipeline holds least privilege
Pipeline steps SHALL run with repository write access withheld from the default token, and every third-party action SHALL be referenced by immutable commit SHA rather than a mutable tag.

#### Scenario: No step can push back
- WHEN any pipeline step inspects its credentials
- THEN no token with repository write scope is available to it
