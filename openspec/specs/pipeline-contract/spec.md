# pipeline-contract Specification

## Purpose

Defines what makes pipeline files and node folders a well-formed Octo project: the pipeline file schema and its strictness, identifier grammar, wiring and edge-name semantics, trigger entry rules, and the invariants that make declared data flow an unambiguous graph.

## Requirements

### Requirement: Pipeline file schema and strictness
A pipeline file is a YAML mapping whose only top-level keys are `params`, `trigger`, and `nodes`. Every level SHALL be validated with unknown fields rejected, and there SHALL be no `deps:` key at any level — wiring through `in:`/`out:` is the only way to express dependencies (D5).

#### Scenario: Anchor-workload file accepted
- WHEN a file uses only the declared keys, with `params` a list of names, `trigger` an optional mapping, and `nodes` a list of node mappings with `name`, `in`, `out`, `retry`, `secrets`, `runtime` keys as applicable
- THEN it passes schema validation

#### Scenario: Unknown field rejected with location
- WHEN a pipeline file contains a key not defined by the schema at any nesting level (e.g. `deps:` or a misspelled `retre:`)
- THEN validation reports an error naming the file, the offending key, and its location

#### Scenario: Cron trigger key rejected
- GIVEN schedule-based triggers live in the real crontab, not in YAML (D14)
- WHEN a pipeline's `trigger` mapping contains a `cron:` key
- THEN validation rejects it as an unknown trigger key

#### Scenario: Out entry with attributes rejected
- WHEN an `out:` entry is a mapping rather than a bare output name (e.g. `- name: usage_report`)
- THEN validation rejects it, stating that output entries are plain names in v1

### Requirement: Field presence and retry shape
The top-level `nodes` key SHALL be present and non-empty, and every node SHALL declare a `name`; all other keys (`params`, `trigger`, and node-level `in`/`out`/`retry`/`secrets`/`runtime`) SHALL be optional. When present, `retry` SHALL be a mapping whose keys are exactly `count` and `backoff`, both required; v1 checks this shape and never interprets values.

#### Scenario: Minimal node accepted
- WHEN a node declares only `name`
- THEN the node passes schema validation

#### Scenario: Nameless node rejected
- WHEN a node mapping declares `out:` but no `name`
- THEN validation reports the missing `name` for that node in that file

#### Scenario: Empty pipeline rejected
- WHEN a pipeline file's `nodes` list is empty
- THEN validation reports that a pipeline must declare at least one node

#### Scenario: Params as mapping rejected
- WHEN `params` is written as a mapping (e.g. `month: {default: 2026-11}`)
- THEN validation rejects it, stating that params are a sequence of bare names with no types or defaults

#### Scenario: Trigger without publish accepted
- WHEN a pipeline declares `trigger: {}`
- THEN it validates as a pipeline that publishes no triggers

#### Scenario: Partial retry rejected
- WHEN a node declares `retry: {count: 3}` with no `backoff`
- THEN validation rejects it, stating that `retry` takes both `count` and `backoff` or is omitted

#### Scenario: Retry with unknown key rejected
- WHEN a node declares `retry: {times: 2}`
- THEN validation rejects `times` as an unknown `retry` key

### Requirement: Identifier grammar
Node names, output names, param names, secret names, and pipeline names (the `.yaml` file stem) SHALL each match `[A-Za-z_][A-Za-z0-9_]*`. This keeps every identifier safe as a path component, an environment variable name, and a segment of a `node.output` reference.

#### Scenario: Kebab-case node name rejected
- WHEN a node is named `fetch-vms`
- THEN validation rejects it, naming the identifier and the required grammar

#### Scenario: Pipeline name with a dot rejected
- WHEN a file is named `openstack.usage.yaml`
- THEN validation rejects it because a dot in the pipeline name would break the `pipeline/node.output` reference grammar

### Requirement: Node names distinct within a pipeline
Node names within one pipeline file SHALL be pairwise distinct. Node names are unique per project because each name maps to exactly one node folder (D19); sharing a node between pipelines therefore means declaring the same name in both pipelines.

#### Scenario: Duplicate node name rejected
- WHEN one pipeline file declares two nodes named `vms`
- THEN validation reports a duplicate-name error naming the file and node

#### Scenario: Same node shared across pipelines accepted
- WHEN two different pipeline files both declare a node named `vms`
- THEN both accept it as the same project node

### Requirement: In-pipeline input resolution
The scalar form `node.output` and an unqualified mapping `from: node.output` SHALL resolve to an output declared by a node of the same pipeline; a reference matching none is a validation error. A scalar containing `/` is rejected teaching the mapping form. A mapping `from:` naming a pipeline SHALL be fully qualified as `pipeline/node.output`, and naming the pipeline's own file is rejected. Cross-pipeline references are checked for syntax only.

#### Scenario: Dangling in-pipeline reference rejected
- WHEN node `ports` declares input `vms.vm_list` but node `vms` declares no `vm_list` output
- THEN validation reports the unresolved reference, naming the consumer and the missing producer output

#### Scenario: Cross-pipeline scalar rejected
- WHEN an `in:` entry is the bare scalar `inventory/fips.fip_list`
- THEN validation rejects it, stating that cross-pipeline inputs use the mapping form with `from:`

#### Scenario: In-pipeline mapping rename accepted
- GIVEN `as:` renames any input, in- or cross-pipeline (IDEA.md node contract)
- WHEN node `billing` declares input `from: ports.port_list` with `as: legacy_port_list`
- THEN the reference resolves against `ports`' declared outputs and the edge name is `legacy_port_list`

#### Scenario: Self-qualified from rejected
- WHEN a node in `openstack_usage.yaml` declares `from: openstack_usage/ports.port_list`
- THEN validation rejects it, stating that in-pipeline inputs carry no pipeline prefix

#### Scenario: Cross-pipeline input accepted on syntax
- WHEN a node declares `from: inventory/fips.fip_list` with `as: fip_list`
- THEN the reference passes this release's checks without resolving whether `inventory` publishes `fip_list`

### Requirement: Edge names and renaming
Each input has an `edge_name` — the referenced output's name, replaced by `as:` when present — which is the filename the node sees under `$IN`. An `as:` value SHALL itself match the identifier grammar. The edge names of one node's inputs SHALL be pairwise distinct; two inputs resolving to the same edge name are a validation error.

#### Scenario: Implicit collision rejected
- WHEN node `billing` takes inputs `ports.port_list` and `from: inventory/ports.port_list` without renaming
- THEN validation rejects the node for two inputs resolving to edge name `port_list`

#### Scenario: Rename resolves the collision
- WHEN the second input carries `as: inv_port_list`
- THEN the node's edge names are distinct and validation passes

#### Scenario: In-pipeline collision fixed by mapping rename
- WHEN node `billing` consumes `a.port_list` and rewrites `b.port_list` as `from: b.port_list` with `as: b_port_list`
- THEN the node's edge names are distinct and validation passes

### Requirement: Wiring cycles rejected
The edges derived from a pipeline's wiring SHALL form a DAG: no directed cycle among the pipeline's own nodes. A cycle is a validation error naming the nodes involved.

#### Scenario: Two-node cycle rejected
- WHEN node `a` consumes `b.out_b` and node `b` consumes `a.out_a`
- THEN validation reports a cycle naming `a` and `b`

#### Scenario: Diamond accepted
- WHEN `b` and `c` both consume `a.out` and `d` consumes both `b.out` and `c.out`
- THEN the wiring passes cycle validation

### Requirement: Node folders exist
Every declared node name SHALL have a directory of the same name directly under the project root (D4: node dirs are named by node). Validation checks the directory's existence only; the presence or executability of any entrypoint inside is execution-time behavior owned by a later change.

#### Scenario: Missing node folder rejected
- WHEN a pipeline declares node `billing` and no directory `billing/` exists at the project root
- THEN validation reports the missing folder, naming the expected path

### Requirement: Trigger entries are qualified and non-self
The value of `trigger.publish` SHALL be a sequence of fully qualified `pipeline/node.output` entries; an unqualified entry is an error teaching the required form. A reference resolving to the pipeline's own name is rejected as a self-trigger cycle (D26). Entries referencing other pipelines are checked for syntax only in this release; cross-pipeline cycle detection is a later change.

#### Scenario: Scalar publish rejected
- WHEN a trigger declares `publish: inventory/ports.port_list` as a bare string
- THEN validation rejects it, stating that `publish` is a list of entries

#### Scenario: Unqualified publish entry rejected
- WHEN a pipeline's trigger lists `ports.port_list`
- THEN validation rejects it and states that trigger entries must name a pipeline

#### Scenario: Self-trigger rejected
- WHEN pipeline `inventory` lists trigger entry `inventory/vms.vm_list`
- THEN validation rejects the entry as a self-trigger cycle

#### Scenario: External trigger accepted on syntax
- WHEN pipeline `openstack_usage` lists trigger entry `inventory/ports.port_list`
- THEN the entry passes this release's checks

### Requirement: Runtime key reserved with process-only value
A node MAY declare `runtime:`, whose only valid v1 value is `process`; omission means `process`. Any other value SHALL be rejected as a reserved-but-unimplemented runtime, keeping the key schema-stable for a future container executor (D18, D10).

#### Scenario: Container runtime rejected honestly
- WHEN a node declares `runtime: container`
- THEN validation rejects it as not implemented in v1 without deleting the key from the schema

### Requirement: Secret and param env-name safety
The engine injects params as `OCTO_PARAM_<name>` and secrets under their verbatim names, so: param names SHALL be distinct within a pipeline; a name SHALL NOT be used as both a param and a secret in one pipeline; secret names SHALL be distinct within a node; and no secret name SHALL be `IN`, `OUT`, or start with `OCTO_`.

#### Scenario: Secret named OUT rejected
- WHEN a node declares secret `OUT`
- THEN validation rejects it as colliding with the engine's input-directory variable

#### Scenario: Secret in reserved namespace rejected
- WHEN a node declares secret `OCTO_PARAM_month`
- THEN validation rejects it for using the reserved `OCTO_` prefix

#### Scenario: Param and secret name overlap rejected
- WHEN a pipeline declares param `month` and a node declares secret `month`
- THEN validation rejects the overlap
