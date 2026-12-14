# Spec Delta

## Purpose

Defines the `octo validate` command: how it discovers the project it checks, its read-only posture, the completeness and teaching quality of its error report, and its exit-status contract.

## ADDED Requirements

### Requirement: Validate scans the current-directory project
`octo validate` SHALL take no positional arguments, treat the current working directory as the project root, and validate every pipeline file matching `*.yaml` directly in it. Files elsewhere — subdirectories, other extensions — are not pipeline files and SHALL NOT be scanned.

#### Scenario: All root pipelines validated
- **WHEN** `octo validate` runs in a directory containing `inventory.yaml` and `openstack-usage.yaml` plus node directories
- **THEN** both files are validated, including checks that span the pair

#### Scenario: Nested YAML ignored
- **WHEN** a node directory contains a `config.yaml` that would fail pipeline schema validation
- **THEN** validate ignores it

### Requirement: Empty project fails teachfully
When the current directory contains no `*.yaml` files, `octo validate` SHALL exit non-zero and its message SHALL state that no pipeline files were found and where pipeline files are expected.

#### Scenario: Validate outside a project
- **WHEN** `octo validate` runs in a directory with no `*.yaml` files
- **THEN** the exit status is non-zero and the message names the expected project layout (pipeline files at the project root)

### Requirement: Validation is read-only
`octo validate` SHALL NOT create, modify, or delete any file or directory, including `.octo/`, and SHALL succeed on a project that has never been run and therefore has no `.octo/` directory.

#### Scenario: First-ever validate on a fresh project
- **WHEN** `octo validate` runs in a valid project with no `.octo/` present
- **THEN** it exits 0 and the directory contains no new files

### Requirement: Complete error reporting in deterministic order
One run of `octo validate` SHALL report all violations found across all scanned pipeline files, not stop at the first, and SHALL present them in a deterministic order (pipeline files sorted by name).

#### Scenario: Multiple violations across files
- **WHEN** two pipeline files contain three violations between them
- **THEN** the run reports all three in a stable, file-sorted order

### Requirement: Errors teach the format
Each validation error SHALL identify the file and location (node, entry, or key path) of the violation, name the rule violated, and state what a correct declaration looks like, so that a first-time author can fix the file from the message alone (D22).

#### Scenario: Dangling reference teaches the grammar
- **WHEN** validation rejects input reference `vms.vm_list` that matches no declared output
- **THEN** the message names the file, the consuming node, the offending reference, and the rule that inputs must name a declared `node.output` of the same pipeline

### Requirement: Exit status contract
`octo validate` SHALL exit 0 when the project satisfies every contract rule and non-zero when any violation is reported.

#### Scenario: Valid project exits zero
- **WHEN** `octo validate` runs on a project with no violations
- **THEN** the exit status is 0 and no error output is produced

#### Scenario: Invalid project exits non-zero
- **WHEN** at least one violation is reported
- **THEN** the exit status is non-zero
