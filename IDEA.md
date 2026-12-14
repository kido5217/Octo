# Octo — IDEA

> Project idea, decision log, and open-question map. Status: **building** — the v1 contract
> is specified and mechanically enforced; the project-graph checks (D26) and the runner
> slice follow.
> Last updated: 2026-12-14.

## The idea in one line

A personal, CLI-first data-pipeline orchestrator in Rust: a pipeline is a DAG **derived
from data wiring** between nodes; each node runs arbitrary code in an isolated process
(containers: an opt-in executor later); all data between nodes flows through an
engine-managed, content-addressed contract — deterministic at artifact-identity level,
not output level. Engine first; web interface (explore mode) optional and later.

## Current state

As of 2026-12-14, after the third archived OpenSpec change.

- **Built:** `octo validate` — two-phase contract checking (strict typed parse, then domain
  checks): schema strictness (unknown fields rejected at every level), identifier grammar,
  in-pipeline wiring and cycles, edge-name uniqueness, trigger syntax and self-trigger
  rejection, secret/param env-name safety, node-folder existence, node-name distinctness
  per file under project-unique node identity (D19). Read-only, one sorted teaching report,
  exit 0/1 (exit 2 for CLI misuse or an unreadable project root). 90 tests.
- **The binding contract** lives in `openspec/specs/pipeline-contract/` and
  `openspec/specs/project-validation/`; infra capabilities (`continuous-integration`,
  `dev-environment`) are specified alongside them. `octo validate` failing is the contract's
  mechanical verdict.
- **Not yet built:** `octo run` / `runs` / `logs` / `retry`, the blob store, SQLite state,
  `$IN`/`$OUT` execution, and the cross-pipeline checks D26 names (`from:` existence,
  publish-trigger cycles, latest-version resolution) — the project-graph change adds those
  checks, then the runner slice builds the execution loop.
- **Toolchain:** all Nix — pinned flake + `rust-toolchain.toml`, `just` recipes; the `ci`
  workflow (`flake check → build+oracle → fmt → clippy → test`) gates every PR and every
  push to `main`.
- **Process:** everything lands as an OpenSpec change → topic branch → PR → adversarial
  review gate → squash-merge. Archived: `nix-dev-env`, `github-ci`, `pipeline-contract-validate`.

## Why this exists (differentiation)

The 2025 ecosystem validated the execution model but left the data model weak:

- **Per-node isolated execution on remote hosts, any language** is now table stakes, not a
  differentiator. Airflow 3 went GA (2025) precisely on AIP-72's Task Execution API —
  client-server split, tasks executing remotely in any environment/language
  ([blog](https://airflow.apache.org/blog/airflow-three-point-oh-is-here/)). Tork already
  runs a task per container, standalone binary → Coordinator+Workers
  ([github.com/runabol/tork](https://github.com/runabol/tork)). Azkaban's containerization
  design doc lists noisy-neighbor isolation (and inflexible scaling) of bare-metal
  executors among its primary motivations
  ([design doc](https://azkaban.readthedocs.io/en/latest/containerization-design.html)).
- **Orchestration shifted workflow-first → data-first** — triggers on data arrival /
  quality conditions, not cron
  ([Databricks](https://www.databricks.com/blog/from-airflow-to-lakeflow-data-first-orchestration);
  Dagster `AutomationCondition`).
- **The gap is the typed data contract between nodes.** Dagster's dynamic partitions — the
  closest analogue to Octo's planned partitioned ("array") outputs — is still an open
  GitHub issue since 2022 ([dagster#9559](https://github.com/dagster-io/dagster/issues/9559)),
  and their docs treat "engine parallelism vs do-it-in-process" as unresolved. **No
  surveyed tool** makes *"the output declares its shape; the engine parallelizes over it"*
  a first-class primitive — and surveying the un-surveyed candidates (Kestra, Argo,
  Flyte — fog item 8) is exactly what could falsify this thesis. That, plus explore-mode
  visualizability falling out of the contract for free, is the defensible thesis.
- Adjacent field: Prefect 3 (Python-decorator ergonomics), Windmill (multi-language script
  primitives), Temporal (durable execution for long-running/stateful AI workflows —
  "Orchestration Showdown", Datum Labs, Jul 2025). Kestra, Argo Workflows, Flyte exist and
  are un-surveyed (see Not yet specified).

**Sequencing stance:** engine first — but the *data contract* is engine work, not UI work:
explore mode is only possible because outputs declare shape. First engine slice:
contract spec → single-binary runner → (blob) execution → triggers. (Contract spec: landed
2026-12-14 as the `pipeline-contract` / `project-validation` specs, enforced by `octo validate`.)

## Anchor workload

Built for its author. First target: **OpenStack operations chains** — e.g. query the API
for VM ids on a CMP host (author's domain term for their managed-cloud host) → query port
ids for those VMs → query floating IPs on those
ports → query billing for their data usage. Chained API/CLI queries, per-item fan-out,
heterogeneous sources, credentials at every step, repeated runs over parameter windows
("last month").

## Core principles

1. **Data flow defines the DAG.** The YAML never states dependencies; an edge exists where
   one node's declared output is named in another node's inputs. Node order in YAML is
   meaningless; a node runs as soon as its inputs exist and resources allow; cycles fail
   validation — wiring cycles within a pipeline, and publish-trigger cycles across the
   project's pipelines. (Dagster-style.)
2. **Data-first, not cron-first.** Pipelines wake on artifact publication; cron is just
   another wake-up source, not the backbone.
3. **The engine owns the data path.** Every node output becomes an immutable,
   content-addressed artifact version. Reproducibility, retries, and future explore mode
   all rest on this; references-only edges would quietly kill the differentiator.
4. **Contract over code.** Nodes talk to the engine only through declared files; no SDK is
   required; any language runs inside a node.
5. **Single static binary, no daemon in v1.** Everything the engine does, one `octo`
   process does from the CLI. Web/daemon graduation is a later, coupled step.

## Architecture

### Project layout

Node names are unique **per project**; a node folder can be wired into several pipelines.

```
project/
  openstack_usage.yaml             # pipeline files sit at project root
  inventory.yaml                   # reuses some of the same nodes
  vms/  ports/  fips/  billing/    # one dir per node; any code inside; git submodules ok
  .octo/                           # SQLite state + artifact store
```

Inside a pipeline YAML a node is addressed `node.output`; from outside the pipeline,
`pipeline/node.output`. A pipeline is named by its file.

### Pipeline file (v1 shape — enforced by `octo validate`)

```yaml
# openstack_usage.yaml
params: [month]

trigger:
  publish: [inventory/ports.port_list]   # artifact-arrival; cron lives in real crontab,
                                         # calling
                                         # `octo run openstack_usage --param month=2026-11`

nodes:
  - name: vms
    out: [vm_list]
  - name: ports
    in: [vms.vm_list]
    out: [port_list]
    retry: {count: 3, backoff: 5m}
    secrets: [OS_TOKEN]
  - name: billing
    in:
      - from: inventory/fips.fip_list   # cross-pipeline: latest published version
        as: fip_list
      - ports.port_list
    out: [usage_report]
```

No `deps:` field, ever. The `in:`/`out:` wiring *is* the graph.

### Node contract

- Working directory = the node's folder; executable per folder convention (e.g. `./run.sh`).
- Inputs arrive as files at `$IN/<edge_name>`; the node writes its declared outputs to
  `$OUT/<output_name>`. Missing or unexpected output files fail the node. `edge_name` is
  the referenced output's name by default; `as:` renames any input (in- or cross-pipeline),
  and `validate` rejects two inputs resolving to the same `edge_name`.
- Run parameters arrive as env vars (`OCTO_PARAM_<name>`); declared secrets are injected
  as env vars.
- `runtime: process` is the v1 default; the `runtime:` key is reserved now so a
  `container` executor arrives without a schema break. Containers are an **optional**
  executor backend, not a v1 requirement.
- v1 fan-out (per-VM, per-port loops) happens **inside** a node over one blob; the engine
  sees a single edge. Engine-level partitioned parallelism waits for the array contract.

### Data layer

- v1 format: **blob only** — opaque bytes + content hash; media-type hints belong to the
  future format system, not the v1 blob (D27). The engine never parses blob contents.
  The format system is pluggable by design; the partitioned "array" output (keyed
  parts and/or splittable row chunks) is the deferred centerpiece.
- Artifact versions are immutable, keyed by run + node + output, stored
  content-addressed under `.octo/`. Storage backend (local dir → S3-class) deferred.
- Cross-pipeline coupling in v1: arrival triggers + explicit "latest published version"
  inputs — **not** direct cross-pipeline DAG edges (avoids run-lifecycle entanglement:
  "which run of A?", partially-failed A, etc.). A cross-pipeline `from:` input resolves
  **once, at run start**, to the latest published version; if none was ever published, the
  run fails immediately at start.

### Execution & scheduling

- One `octo` binary. The executor is an interface, remote-ready from the first commit;
  v1 implements the local-process executor only.
- Independent nodes execute in parallel; concurrency cap configurable, default = cores.
- Triggers v1: manual CLI; external crontab invoking `octo run`; artifact-arrival,
  propagated **synchronously at publish time** (a run publishing a new version launches
  subscribers immediately). Wakes missed while the machine is off are lost by design in
  v1.
- **No scheduler daemon** in v1. A resident `octo scheduler` and the web server graduate
  together.

### Failure semantics

- At-least-once execution. Per-node retry count/backoff in YAML (default: 2 retries).
- Idempotency of side-effecting nodes (API writes, billing queries) is the **node
  author's responsibility** — a stated design tenet, not an engine feature. No
  exactly-once machinery.
- A run record is immutable: params, node-code snapshot (folder content hashes including
  submodule pointers), per-attempt logs, produced artifact versions.
- `octo retry <run>` reuses the run's already-successful nodes and executes from the first
  failure onward **into a successor run record** — the original run is never modified, so
  run immutability holds, and the lineage original ← retry is explicit. Cross-run
  memoization (reuse a previous run's output when inputs + code are unchanged) is deferred
  — cheap to add once content-addressing exists.

### State

Own minimal state machine: runs, node attempts, trigger subscriptions as data. **SQLite**
for development and the personal deployment; Postgres supported later. No Temporal-class
durable-execution dependency (its runtime coupling is hostile to "arbitrary code
anywhere" and to the CLI-first grain).

### CLI — full v1 surface

```
octo validate                  # ✓ built — schema + wiring + uniqueness checks; errors teach the format
octo run <pipeline> [--param k=v ...]   # one run of one pipeline; also the crontab entrypoint
octo runs                      # history + status
octo logs <run> [node] [--attempt n]
octo retry <run>
```

`validate` carries the single-pipeline and project-wide checks; the cross-pipeline parts —
publish-trigger-cycle detection, `from:` existence (D26) — arrive with the project-graph
change.

No scaffolder (`octo new`): hand-writing one YAML + folders is the whole onboarding.

### Web / explore mode (future phase, deliberately undesigned)

Run everything from the CLI; the web UI is optional and additive. Its mandatory feature is
**explore mode**: visualize each node's artifact versions — charts, tables, previews. The
visual contract (what makes a blob previewable: `media_type`, declared preview schema,
part-level indexing later) is an open question; the array/partition design and the explore
contract will likely co-evolve.

## Glossary

| Term | Definition |
|---|---|
| **Project** | A directory holding pipeline files, node folders, and engine state. The unit of deployment. |
| **Pipeline** | One named YAML file in a project: a set of node wirings, params, and triggers. |
| **Node** | A project-unique name for a piece of executable code and its declared inputs/outputs. The unit of execution. |
| **Edge** | A declared flow of one artifact from a node's output into another node's input. Edges collectively are the DAG. |
| **Run** | One immutable execution of a pipeline under a specific set of params. |
| **Attempt** | One try of a single node within a run; the unit that succeeds or fails and owns logs. |
| **Artifact version** | The immutable, content-addressed result produced by a successful attempt for one declared output. |
| **Blob** | The v1 artifact format: opaque bytes identified by content hash; no media-type hint in v1 (D27). |
| **Trigger** | A reason a run starts: manual command, schedule tick, or an artifact publication. |
| **Secret** | A named credential the engine injects into a node without ever persisting its value. |
| **Param** | A named value supplied at run time, visible to every node. |
| **Executor** | The engine component that actually launches a node. |
| **Publish** | The moment a run makes a new artifact version visible. |

## Decisions so far

| # | Decision | Rationale |
|---|---|---|
| D1 | Personal tool; anchor workload = OpenStack ops chains (VMs→ports→FIPs→billing) | Real recurring pain; exercises chained queries, fan-out, credentials, parameterized windows |
| D2 | Engine-managed content-addressed artifact store | Engine-blindness on edges kills reproducibility, retry reuse, explore mode, determinism |
| D3 | v1 blob-only; formats pluggable; array/partitions deferred | Land the contract skeleton first; partition semantics are the hard 20% and need their own think |
| D4 | Pipeline YAMLs at project root (no `pipelines/` subdir); node dirs named by node; git submodules allowed | Convention over configuration; git-native; submodules share nodes across projects |
| D5 | Data flow defines the DAG; no `deps:` | Wiring *is* the graph (Dagster's asset lesson); fewer ways to lie about dependencies |
| D6 | Data-first trigger model | The 2025 direction (Lakeflow, Dagster automation conditions); avoids the cron→event scheduler rewrite |
| D7 | Single binary; executor interface remote-ready day one | Tork's standalone→distributed path; keeps dev a one-process affair |
| D8 | Own minimal state machine; SQLite dev → Postgres later | Durable-execution runtimes (Temporal) couple execution model to their runtime; ops-hostile to CLI-first |
| D9 | File-based `$IN`/`$OUT` node contract, declared edge names | Works with any language, zero SDK; engine can validate output completeness |
| D10 | Process isolation in v1; containers an optional `runtime:` later | Deliberate softening of "every node isolated"; executor interface keeps the promise recoverable |
| D11 | v1 fan-out lives inside nodes | Direct consequence of blob-first; engine-level partitioning comes with arrays |
| D12 | Parameterized runs; immutable content-addressed versions | Reproducibility, diffable history, and explore mode for free later |
| D13 | Secrets declared by name, injected as env, never persisted | Minimal safe posture for a personal tool; values out of state and logs |
| D14 | Triggers v1: manual + external cron + artifact-arrival | Covers the anchor workload without any resident process |
| D15 | At-least-once + per-node retry; idempotency is the author's job | Exactly-once is a cost v1 can't pay |
| D16 | Engine implemented in Rust | Owner's maintenance choice; static binaries serve D7 |
| D17 | Product/CLI name: Octo / `octo` | — |
| D18 | Inputs reference `node.output`; `runtime:` key reserved in schema now | Explicit, rename-safe, scales to cross-pipeline refs; no future schema break for containers |
| D19 | Multiple pipelines per project; node folders shared across pipelines; names unique per project | Shared steps (e.g. `vms`) without duplication |
| D20 | No scheduler daemon in v1: external cron + publish-time propagation | Daemon graduates together with the web server |
| D21 | `retry` reuses successful nodes within a run; cross-run memoization deferred | Useful retry without building a cache subsystem |
| D22 | Five CLI commands; no scaffolder | `validate` errors carry the learning; scaffold is dead weight for one user |
| D23 | Parallel execution of independent nodes (cap = cores, configurable); immutable run record incl. code+submodule snapshot; blob = bytes + hash (media typing deferred — see D27) | The minimum consistent with D12/D15 |
| D24 | No cross-pipeline DAG edges; arrival trigger + latest-version input only | Cross-pipeline edges drag run-lifecycle questions into every validation; trigger+latest answers them cheaply |
| D25 | `retry` writes a successor run record reusing the original's artifact versions; the original is never modified | Pinned at review gate: makes D21's reuse concrete while preserving run immutability (D23) |
| D26 | Cross-pipeline `from:` inputs resolve once at run start to the latest published version (never-published fails the run at start); `validate` also detects cross-pipeline publish-trigger cycles | Pinned at review gate: makes D24 executable; consistent with principle 1's cycle rule |
| D27 | Blob = bytes + content hash only; `media_type` and any declarative output attribute defer to the pluggable format system (amends D23) | v1 has no declaration site — scalar `out:` entries can't carry attributes and the engine never parses contents; the only planned consumers (explore mode, the array contract) are where media typing gets designed properly |

## Not yet specified (fog — in scope, deliberately unsharpened)

Ordered roughly by when each must be resolved.

1. **Array/partition contract** — the differentiator. Keyed logical parts (engine
   parallelizes one step per key) vs ordered row chunks (engine splits/merges
   arbitrarily) vs layered (parts universal, tabular encoding on top). Interaction with
   blob (does a blob degenerate to "one part"?), part-level storage layout, partial
   failure across parts. Likely co-designed with explore mode.
2. **Explore-mode visual contract** — what in an artifact version makes it previewable as
   table/chart/file; where the declaration lives (output spec? media-type registry?).
3. **Remote-host executor transport** — SSH vs a thin worker daemon vs k8s job; how the
   artifact store is reached from a remote node.
4. **Artifact-store backends** — local dir is v1 default; object storage (S3-class) and
   what changes in the content-addressing scheme.
5. **Cross-run memoization keying** — exact key (code hash + submodule pointers + params +
   input versions) and invalidation rules.
6. **Scheduler daemon + web server** — their joint graduation; daemon state, restart
   semantics, missed-wake policy.
7. **Cross-project lineage/catalog** — when more than one project exists, what names
   artifacts globally.
8. **Survey gaps** — Kestra, Argo Workflows, Flyte not yet assessed (un-grounded in this
   effort's research).

## Out of scope (for this effort)

- Multi-user auth, tenancy, RBAC — Octo is a personal tool; revisit only if the
  destination is redrawn.
- Managed/cloud offering.
- Exactly-once execution machinery.
