# Spec Delta

## Purpose

Defines the mechanical verification the project owes every change: what the CI pipeline must prove, with what environment identity, and under which security and reliability constraints.

## ADDED Requirements

### Requirement: Every change is mechanically verified
The project SHALL run its verification pipeline on every pull request **that changes non-documentation paths** and on every push to `main`, and the run SHALL fail when any verification step fails.

#### Scenario: PR receives a verdict
- WHEN a pull request touching non-documentation paths is opened or updated
- THEN a pipeline run executes against the pull request (merge ref by default) and reports success or failure per step

#### Scenario: Push to main is verified
- WHEN any commit is pushed directly to `main`
- THEN a pipeline run executes against that commit and reports success or failure

#### Scenario: Failing check blocks the run
- WHEN any verification step exits non-zero on the pull request's merge ref
- THEN the run is marked failed

### Requirement: CI verifies through the pinned environment
The pipeline SHALL execute through the repository's pinned Nix environment (`flake.lock` + `rust-toolchain.toml`) and SHALL NOT depend on any toolchain preinstalled on the runner.

#### Scenario: Same compiler as a clean local checkout
- WHEN the pipeline runs the verification steps
- THEN the job log shows `rustc --version` and its resolved store path equal to what `nix develop` resolves for the same `flake.lock` on a clean local checkout

### Requirement: Verification proves the canonical checks
The pipeline SHALL execute, in order: the flake's own checks, the package build plus the binary oracle (binary prints `octo <version>` and exits 0, version asserted against `Cargo.toml`), a formatting check (`cargo fmt --check`), clippy with warnings-as-errors, and the test suite.

#### Scenario: Green run proves all five
- WHEN a pipeline run succeeds
- THEN flake checks passed, the built binary satisfied the oracle, `cargo fmt --check` exited clean, clippy exited clean under `-D warnings`, and the test suite executed with exit 0

### Requirement: Cache is advisory, never load-bearing
Pipeline correctness SHALL NOT depend on any cache: a cold or missing cache MUST NOT fail a run, and every cache SAVE MUST go to a bucket keyed on the run's own `flake.lock` contents.

#### Scenario: Cold cache run still passes
- WHEN the pipeline runs with no restorable cache
- THEN the run completes successfully with only longer duration

#### Scenario: Lockfile change moves the save bucket
- WHEN a run's `flake.lock` differs from the one a previous run saved under
- THEN that run's cache save is stored under a new key derived from the changed lockfile, and the run is green with restored cache treated as pure speedup

### Requirement: Pipeline holds least privilege
Pipeline steps SHALL run with repository write access withheld from the default token, and every third-party action SHALL be referenced by immutable commit SHA rather than a mutable tag.

#### Scenario: No step can push back
- WHEN any pipeline step inspects its credentials
- THEN no token with repository write scope is available to it
