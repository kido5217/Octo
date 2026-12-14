//! Phase-2 domain checks (design D-3): free functions over the parsed project,
//! each independently unit-testable, all returning `Vec<Violation>` for the
//! one collected, sorted report (design D-4).

use std::collections::{HashMap, HashSet};

use crate::model::InputEntry;
use crate::refs::{self, IDENTIFIER_GRAMMAR};
use crate::report::Violation;
use crate::scan::{ParsedPipeline, Scan};

/// Every within-file check plus the cross-file node-folder check.
pub fn check_project(scan: &Scan) -> Vec<Violation> {
    let mut violations = Vec::new();
    for pipeline in &scan.pipelines {
        violations.extend(check_identifiers(pipeline));
        violations.extend(check_duplicate_nodes(pipeline));
        violations.extend(check_env_names(pipeline));
        violations.extend(check_inputs(pipeline));
        violations.extend(check_cycles(pipeline));
        violations.extend(check_triggers(pipeline));
    }
    violations.extend(check_node_folders(scan));
    violations
}

// ---------------------------------------------------------------------------
// identifier grammar (task 3.7)
// ---------------------------------------------------------------------------

fn identifier_violation(file: &str, kind: &str, name: &str, context: &str) -> Violation {
    Violation::new(
        file,
        "identifier-grammar",
        format!(
            "{kind} `{name}` does not match the required grammar {IDENTIFIER_GRAMMAR} — every \
             name must be safe as a path component, an environment variable name, and a segment \
             of a `node.output` reference",
        ),
    )
    .in_context(context.to_owned())
}

fn is_valid_identifier(name: &str) -> bool {
    refs::is_identifier(name)
}

/// Node, output, param, secret names and `as:` values (pipeline names are
/// file stems, checked at scan time).
pub fn check_identifiers(pipeline: &ParsedPipeline) -> Vec<Violation> {
    let mut violations = Vec::new();
    for param in &pipeline.model.params {
        if !is_valid_identifier(param) {
            violations.push(identifier_violation(
                &pipeline.file_name,
                "param",
                param,
                &format!("pipeline `{}` param", pipeline.pipeline_name),
            ));
        }
    }
    for node in &pipeline.model.nodes {
        if !is_valid_identifier(&node.name) {
            violations.push(identifier_violation(
                &pipeline.file_name,
                "node",
                &node.name,
                &format!("node `{}`", node.name),
            ));
        }
        for output in &node.out {
            if !is_valid_identifier(output) {
                violations.push(identifier_violation(
                    &pipeline.file_name,
                    "output",
                    output,
                    &format!("node `{}` output", node.name),
                ));
            }
        }
        for secret in &node.secrets {
            if !is_valid_identifier(secret) {
                violations.push(identifier_violation(
                    &pipeline.file_name,
                    "secret",
                    secret,
                    &format!("node `{}` secret", node.name),
                ));
            }
        }
        for input in &node.inputs {
            let as_name = match input {
                InputEntry::Scalar { .. } => None,
                InputEntry::Mapping { as_name, .. } => as_name.as_deref(),
            };
            if let Some(as_name) = as_name
                && !is_valid_identifier(as_name)
            {
                violations.push(identifier_violation(
                    &pipeline.file_name,
                    "edge name",
                    as_name,
                    &format!("node `{}` input rename", node.name),
                ));
            }
        }
    }
    violations
}

// ---------------------------------------------------------------------------
// duplicate node names within one file (task 3.4)
// ---------------------------------------------------------------------------

/// Node names are unique per project because each names exactly one node
/// folder (D19) — sharing a node means declaring the same name in both
/// pipelines, so only within-file duplicates are violations.
pub fn check_duplicate_nodes(pipeline: &ParsedPipeline) -> Vec<Violation> {
    let mut seen = HashSet::new();
    let mut reported = HashSet::new();
    let mut violations = Vec::new();
    for node in &pipeline.model.nodes {
        if !seen.insert(node.name.as_str()) && reported.insert(node.name.as_str()) {
            violations.push(
                Violation::new(
                    &pipeline.file_name,
                    "duplicate-node-name",
                    format!(
                        "node `{}` is declared twice in this file — each node names one project \
                         folder and may be declared once per pipeline (share a node by \
                         declaring the same name in different pipeline files)",
                        node.name
                    ),
                )
                .in_context(format!("node `{}`", node.name)),
            );
        }
    }
    violations
}

// ---------------------------------------------------------------------------
// env-name safety for secrets and params (task 3.6)
// ---------------------------------------------------------------------------

/// Params arrive as `OCTO_PARAM_<name>` and secrets verbatim as env vars, so
/// the declared names must not collide with each other, with `$IN`/`$OUT`, or
/// with the engine's `OCTO_` namespace.
pub fn check_env_names(pipeline: &ParsedPipeline) -> Vec<Violation> {
    let mut violations = Vec::new();
    let file = &pipeline.file_name;

    let mut params = HashSet::new();
    let mut reported = HashSet::new();
    for param in &pipeline.model.params {
        if !params.insert(param.as_str()) && reported.insert(param.as_str()) {
            violations.push(
                Violation::new(
                    file,
                    "duplicate-param",
                    format!(
                        "param `{param}` is declared twice — param names must be distinct \
                         within a pipeline (each becomes `OCTO_PARAM_{param}`)"
                    ),
                )
                .in_context(format!("pipeline `{}` param", pipeline.pipeline_name)),
            );
        }
    }

    for node in &pipeline.model.nodes {
        let mut secrets = HashSet::new();
        let mut node_reported = HashSet::new();
        for secret in &node.secrets {
            if !secrets.insert(secret.as_str()) && node_reported.insert(secret.as_str()) {
                violations.push(
                    Violation::new(
                        file,
                        "duplicate-secret",
                        format!(
                            "secret `{secret}` is declared twice on node `{}` — a name may be \
                             declared once per node",
                            node.name
                        ),
                    )
                    .in_context(format!("node `{}` secret", node.name)),
                );
            }
            if refs::is_engine_env_name(secret) {
                violations.push(
                    Violation::new(
                        file,
                        "reserved-secret",
                        format!(
                            "secret `{secret}` collides with the engine's `${secret}` input/\
                             output directory variable — the engine would overwrite it; name \
                             the secret something else (e.g. `DEPLOY_OUT`)"
                        ),
                    )
                    .in_context(format!("node `{}` secret", node.name)),
                );
            }
            if refs::is_engine_prefixed(secret) {
                violations.push(
                    Violation::new(
                        file,
                        "reserved-secret",
                        format!(
                            "secret `{secret}` uses the reserved `OCTO_` prefix — that \
                             namespace belongs to the engine (`OCTO_PARAM_*`, `$IN`, `$OUT`); \
                             drop the prefix"
                        ),
                    )
                    .in_context(format!("node `{}` secret", node.name)),
                );
            }
            if params.contains(secret.as_str()) {
                violations.push(
                    Violation::new(
                        file,
                        "param-secret-overlap",
                        format!(
                            "`{secret}` is declared as both a param of pipeline `{}` and a \
                             secret of node `{}` — a name is one or the other, never both \
                             (it would arrive as `OCTO_PARAM_{secret}` and as `{secret}`)",
                            pipeline.pipeline_name, node.name
                        ),
                    )
                    .in_context(format!("node `{}` secret", node.name)),
                );
            }
        }
    }
    violations
}

// ---------------------------------------------------------------------------
// input resolution, references, edge names (task 3.2)
// ---------------------------------------------------------------------------

/// Declared outputs per node name (same-pipeline views).
fn declared_outputs(pipeline: &ParsedPipeline) -> HashMap<&str, HashSet<&str>> {
    let mut map: HashMap<&str, HashSet<&str>> = HashMap::new();
    for node in &pipeline.model.nodes {
        let entry = map.entry(&node.name).or_default();
        entry.extend(node.out.iter().map(String::as_str));
    }
    map
}

/// The reference and optional rename of one `in:` entry.
fn entry_parts(entry: &InputEntry) -> (&str, Option<&str>) {
    match entry {
        InputEntry::Scalar { reference } => (reference, None),
        InputEntry::Mapping { from, as_name } => (from, as_name.as_deref()),
    }
}

/// The edge name of one input: `as:` wins, else the referenced output name
/// (IDEA.md node contract — the filename the node sees under `$IN`).
fn edge_name<'a>(reference: &'a str, as_name: Option<&'a str>) -> Option<&'a str> {
    let output = if reference.contains('/') {
        refs::parse_qualified(reference)?.output
    } else {
        refs::parse_node_output(reference)?.output
    };
    Some(as_name.unwrap_or(output))
}

/// Same-pipeline resolution, reference shapes, and per-node edge-name
/// uniqueness. Cross-pipeline references are syntax-checked only in this
/// release (the project-graph change owns resolution).
pub fn check_inputs(pipeline: &ParsedPipeline) -> Vec<Violation> {
    let mut violations = Vec::new();
    let file = &pipeline.file_name;
    let outputs = declared_outputs(pipeline);

    for node in &pipeline.model.nodes {
        let mut edge_users: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut edge_order = Vec::new();
        let mut collisions = HashSet::new();

        for entry in &node.inputs {
            let (reference, as_name) = entry_parts(entry);

            if reference.contains('/') {
                match refs::parse_qualified(reference) {
                    None => violations.push(
                        Violation::new(
                            file,
                            "reference-shape",
                            format!(
                                "input `{reference}` does not match `pipeline/node.output` — a \
                                 cross-pipeline input is written e.g. \
                                 `from: inventory/fips.fip_list`"
                            ),
                        )
                        .in_context(format!("node `{}` input", node.name)),
                    ),
                    Some(qualified) => {
                        if qualified.pipeline == pipeline.pipeline_name {
                            violations.push(
                                Violation::new(
                                    file,
                                    "self-qualified-input",
                                    format!(
                                        "input `{reference}` names this file's own pipeline — \
                                         in-pipeline inputs carry no pipeline prefix: write \
                                         `{}.{}`",
                                        qualified.node, qualified.output
                                    ),
                                )
                                .in_context(format!("node `{}` input", node.name)),
                            );
                        } else {
                            for (kind, part) in [
                                ("pipeline", qualified.pipeline),
                                ("node", qualified.node),
                                ("output", qualified.output),
                            ] {
                                if !is_valid_identifier(part) {
                                    violations.push(identifier_violation(
                                        file,
                                        kind,
                                        part,
                                        &format!("node `{}` input `{reference}`", node.name),
                                    ));
                                }
                            }
                        }
                    }
                }
            } else {
                match refs::parse_node_output(reference) {
                    None => violations.push(
                        Violation::new(
                            file,
                            "reference-shape",
                            format!(
                                "input `{reference}` does not match `node.output` — a \
                                 same-pipeline input names another node's declared output, \
                                 e.g. `vms.vm_list`"
                            ),
                        )
                        .in_context(format!("node `{}` input", node.name)),
                    ),
                    Some(target) => {
                        for (kind, part) in [("node", target.node), ("output", target.output)] {
                            if !is_valid_identifier(part) {
                                violations.push(identifier_violation(
                                    file,
                                    kind,
                                    part,
                                    &format!("node `{}` input `{reference}`", node.name),
                                ));
                            }
                        }
                        match outputs.get(target.node) {
                            None => violations.push(
                                Violation::new(
                                    file,
                                    "unresolved-input",
                                    format!(
                                        "input `{reference}` on node `{}` does not resolve: \
                                         this pipeline declares no node `{target}` — same-\
                                         pipeline inputs must name a declared `node.output` \
                                         of a node in this file",
                                        node.name,
                                        target = target.node
                                    ),
                                )
                                .in_context(format!("node `{}` input", node.name)),
                            ),
                            Some(declared) => {
                                if !declared.contains(target.output) {
                                    violations.push(
                                        Violation::new(
                                            file,
                                            "unresolved-input",
                                            format!(
                                                "input `{reference}` on node `{}` does not \
                                                 resolve: node `{}` declares no output `{}` \
                                                 — same-pipeline inputs must name a declared \
                                                 `node.output` of a node in this file",
                                                node.name, target.node, target.output
                                            ),
                                        )
                                        .in_context(format!("node `{}` input", node.name)),
                                    );
                                }
                            }
                        }
                    }
                }
            }

            // Edge names must be distinct per node: they are the filenames
            // under $IN. Unparseable references already have their own error.
            if let Some(name) = edge_name(reference, as_name) {
                let users = edge_users.entry(name).or_insert_with(|| {
                    edge_order.push(name);
                    Vec::new()
                });
                users.push(reference);
            }
        }

        for name in edge_order {
            let users = edge_users.get(name).expect("edge recorded");
            if users.len() > 1 && collisions.insert(name) {
                let listed = users
                    .iter()
                    .map(|u| format!("`{u}`"))
                    .collect::<Vec<_>>()
                    .join(" and ");
                let suggestion = format!("{name}_2");
                violations.push(
                    Violation::new(
                        file,
                        "edge-name-collision",
                        format!(
                            "inputs {listed} of node `{}` all resolve to edge name `{name}` — \
                             the files under `$IN` are named by edge name, so one would \
                             overwrite the other; rename one input with `as:` (e.g. \
                             `as: {suggestion}`)",
                            node.name,
                        ),
                    )
                    .in_context(format!("node `{}` inputs", node.name)),
                );
            }
        }
    }
    violations
}

// ---------------------------------------------------------------------------
// wiring cycles (task 3.3, design D-7)
// ---------------------------------------------------------------------------

/// Producer → consumer edges among this pipeline's own nodes, from
/// same-pipeline inputs that resolve to a declared node.
fn wiring_edges(pipeline: &ParsedPipeline) -> (Vec<&str>, Vec<(&str, &str)>) {
    let outputs = declared_outputs(pipeline);
    let node_order: Vec<&str> = {
        let mut seen = HashSet::new();
        pipeline
            .model
            .nodes
            .iter()
            .map(|n| n.name.as_str())
            .filter(|name| seen.insert(*name))
            .collect()
    };
    let mut edges = Vec::new();
    for node in &pipeline.model.nodes {
        for entry in &node.inputs {
            let (reference, _) = entry_parts(entry);
            if reference.contains('/') {
                // Cross-pipeline edges arrive with the project graph, not the
                // wiring DAG; self-qualified references are rejected elsewhere.
                continue;
            }
            if let Some(target) = refs::parse_node_output(reference)
                && outputs.contains_key(target.node)
            {
                edges.push((target.node, node.name.as_str()));
            }
        }
    }
    (node_order, edges)
}

/// The pipeline's own wiring must be a DAG. Reports the first cycle found per
/// connected DFS component, naming the nodes on the cycle path.
pub fn check_cycles(pipeline: &ParsedPipeline) -> Vec<Violation> {
    let (nodes, edges) = wiring_edges(pipeline);
    let mut successors: HashMap<&str, Vec<&str>> = HashMap::new();
    for (from, to) in &edges {
        successors.entry(from).or_default().push(to);
    }

    const WHITE: u8 = 0;
    const GRAY: u8 = 1;
    const BLACK: u8 = 2;
    let mut color: HashMap<&str, u8> = nodes.iter().map(|n| (*n, WHITE)).collect();
    let mut violations = Vec::new();

    for start in &nodes {
        if color.get(start) != Some(&WHITE) {
            continue;
        }
        // Iterative DFS with an explicit stack (a YAML file may declare many
        // nodes; no stack-overflow risk from the shape of the data).
        let mut stack: Vec<(&str, usize)> = vec![(start, 0)];
        let mut path: Vec<&str> = Vec::new();
        let mut reported = false;
        *color.get_mut(start).expect("node colored") = GRAY;
        path.push(start);
        while let Some((node, cursor)) = stack.last_mut() {
            if reported {
                // Unwind this component quietly after the first cycle report.
                let (done, _) = stack.pop().expect("stack non-empty");
                *color.get_mut(done).expect("colored") = BLACK;
                path.pop();
                continue;
            }
            let next = successors
                .get(node)
                .and_then(|list| list.get(*cursor))
                .copied();
            if let Some(next) = next {
                *cursor += 1;
                match color.get(next).copied().unwrap_or(WHITE) {
                    GRAY => {
                        // Back edge: the cycle is the gray suffix of `path`.
                        let mut cycle: Vec<&str> =
                            path.iter().skip_while(|n| **n != next).copied().collect();
                        cycle.push(next);
                        violations.push(
                            Violation::new(
                                &pipeline.file_name,
                                "wiring-cycle",
                                format!(
                                    "wiring cycle: {} — a node's inputs must come from nodes \
                                     that finish before it (the wiring must be a DAG)",
                                    cycle
                                        .iter()
                                        .map(|n| format!("`{n}`"))
                                        .collect::<Vec<_>>()
                                        .join(" → ")
                                ),
                            )
                            .in_context(format!("pipeline `{}` wiring", pipeline.pipeline_name)),
                        );
                        reported = true;
                    }
                    WHITE => {
                        *color.get_mut(next).expect("node colored") = GRAY;
                        stack.push((next, 0));
                        path.push(next);
                    }
                    _ => {}
                }
            } else {
                let (done, _) = stack.pop().expect("stack non-empty");
                *color.get_mut(done).expect("colored") = BLACK;
                path.pop();
            }
        }
    }
    violations
}

// ---------------------------------------------------------------------------
// trigger entries (task 3.5)
// ---------------------------------------------------------------------------

/// `trigger.publish` entries are fully qualified `pipeline/node.output` and
/// never point at the pipeline's own name (D26's single-file share). Entries
/// naming other pipelines pass on syntax in this release.
pub fn check_triggers(pipeline: &ParsedPipeline) -> Vec<Violation> {
    let mut violations = Vec::new();
    let Some(publish) = pipeline
        .model
        .trigger
        .as_ref()
        .and_then(|t| t.publish.as_ref())
    else {
        return violations;
    };
    for entry in publish {
        let context = format!("trigger entry `{entry}`");
        if !entry.contains('/') {
            violations.push(
                Violation::new(
                    &pipeline.file_name,
                    "trigger-unqualified",
                    format!(
                        "trigger entry `{entry}` must name a pipeline: entries are fully \
                         qualified `pipeline/node.output` (e.g. `inventory/{entry}`)"
                    ),
                )
                .in_context(context),
            );
            continue;
        }
        match refs::parse_qualified(entry) {
            None => violations.push(
                Violation::new(
                    &pipeline.file_name,
                    "trigger-entry-shape",
                    format!(
                        "trigger entry `{entry}` does not match `pipeline/node.output` — e.g. \
                         `inventory/ports.port_list`"
                    ),
                )
                .in_context(context),
            ),
            Some(qualified) => {
                if qualified.pipeline == pipeline.pipeline_name {
                    violations.push(
                        Violation::new(
                            &pipeline.file_name,
                            "self-trigger",
                            format!(
                                "trigger entry `{entry}` subscribes pipeline `{}` to its own \
                                 output — a self-trigger cycle: publishing would re-trigger \
                                 the run that published (D26); trigger it from another \
                                 pipeline's output",
                                pipeline.pipeline_name
                            ),
                        )
                        .in_context(context),
                    );
                    continue;
                }
                for (kind, part) in [
                    ("pipeline", qualified.pipeline),
                    ("node", qualified.node),
                    ("output", qualified.output),
                ] {
                    if !is_valid_identifier(part) {
                        violations.push(identifier_violation(
                            &pipeline.file_name,
                            kind,
                            part,
                            &format!("trigger entry `{entry}`"),
                        ));
                    }
                }
            }
        }
    }
    violations
}

// ---------------------------------------------------------------------------
// node folders (task 3.4, D4/D19)
// ---------------------------------------------------------------------------

/// Every declared node needs its folder at the project root (existence only:
/// entrypoint semantics belong to the executor's change). A node whose name
/// is also grammar-invalid gets both violations — the folder really is
/// missing too, and fixing one violation won't hide the other.
pub fn check_node_folders(scan: &Scan) -> Vec<Violation> {
    let mut violations = Vec::new();
    for pipeline in &scan.pipelines {
        let mut reported = HashSet::new();
        for node in &pipeline.model.nodes {
            if !scan.node_folder(&node.name).is_dir() && reported.insert(node.name.clone()) {
                violations.push(
                    Violation::new(
                        &pipeline.file_name,
                        "missing-node-folder",
                        format!(
                            "node `{}` has no folder — Octo expects a directory named after \
                             each node directly at the project root: `{}/`",
                            node.name, node.name
                        ),
                    )
                    .in_context(format!("node `{}`", node.name)),
                );
            }
        }
    }
    violations
}

// ---------------------------------------------------------------------------
// tests (tasks 3.2 – 3.7)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model;
    use crate::testutil::Scratch;

    fn pipeline(name: &str, text: &str) -> ParsedPipeline {
        let model = model::parse_pipeline(&format!("{name}.yaml"), text)
            .unwrap_or_else(|errors| panic!("fixture must parse: {errors:?}"));
        ParsedPipeline {
            file_name: format!("{name}.yaml"),
            pipeline_name: name.to_owned(),
            model,
        }
    }

    #[track_caller]
    fn assert_violations(violations: &[Violation], expected: &[(&str, &[&str])]) {
        let got: Vec<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
        let want: Vec<&str> = expected.iter().map(|(rule, _)| *rule).collect();
        assert_eq!(
            got,
            want,
            "unexpected violations:\n{}",
            violations
                .iter()
                .map(|v| format!("  [{}] {}", v.rule, v.message))
                .collect::<Vec<_>>()
                .join("\n")
        );
        for (index, (_, terms)) in expected.iter().enumerate() {
            for term in terms.iter() {
                assert!(
                    violations[index].message.contains(term),
                    "violation {} must name {term:?}, got: {}",
                    violations[index].rule,
                    violations[index].message
                );
            }
        }
    }

    /// No violations at all.
    #[track_caller]
    fn assert_clean(violations: &[Violation]) {
        assert!(
            violations.is_empty(),
            "expected clean, got: {:?}",
            violations.iter().map(|v| &v.message).collect::<Vec<_>>()
        );
    }

    // -- input resolution (3.2) -----------------------------------------------

    #[test]
    fn dangling_reference_names_consumer_and_missing_output() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: vms\n    out: [other]\n  - name: ports\n    in: [vms.vm_list]\n",
        );
        let violations = check_inputs(&p);
        assert_violations(
            &violations,
            &[(
                "unresolved-input",
                &["ports", "vms.vm_list", "vm_list", "node.output"],
            )],
        );
    }

    #[test]
    fn unqualified_mapping_from_resolves_in_pipeline_with_rename() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: ports\n    out: [port_list]\n  - name: billing\n    in:\n      - from: ports.port_list\n        as: legacy_port_list\n",
        );
        assert_clean(&check_inputs(&p));
    }

    #[test]
    fn self_qualified_from_is_rejected() {
        let p = pipeline(
            "openstack_usage",
            "nodes:\n  - name: ports\n    out: [port_list]\n  - name: billing\n    in:\n      - from: openstack_usage/ports.port_list\n",
        );
        assert_violations(
            &check_inputs(&p),
            &[(
                "self-qualified-input",
                &[
                    "openstack_usage/ports.port_list",
                    "no pipeline prefix",
                    "ports.port_list",
                ],
            )],
        );
    }

    #[test]
    fn cross_pipeline_from_passes_on_syntax_only() {
        let p = pipeline(
            "openstack_usage",
            "nodes:\n  - name: billing\n    in:\n      - from: inventory/fips.fip_list\n        as: fip_list\n",
        );
        assert_clean(&check_inputs(&p));
    }

    #[test]
    fn implicit_edge_name_collision_is_rejected() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: ports\n    out: [port_list]\n  - name: billing\n    in:\n      - ports.port_list\n      - from: inventory/ports.port_list\n",
        );
        assert_violations(
            &check_inputs(&p),
            &[("edge-name-collision", &["billing", "port_list"])],
        );
    }

    #[test]
    fn rename_resolves_cross_pipeline_collision() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: ports\n    out: [port_list]\n  - name: billing\n    in:\n      - ports.port_list\n      - from: inventory/ports.port_list\n        as: inv_port_list\n",
        );
        assert_clean(&check_inputs(&p));
    }

    #[test]
    fn rename_resolves_in_pipeline_collision() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: a\n    out: [port_list]\n  - name: b\n    out: [port_list]\n  - name: billing\n    in:\n      - a.port_list\n      - from: b.port_list\n        as: b_port_list\n",
        );
        assert_clean(&check_inputs(&p));
    }

    #[test]
    fn bad_reference_shapes_are_rejected() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: a\n    in:\n      - bare_node\n      - from: too/many/slashes.x\n",
        );
        assert_violations(
            &check_inputs(&p),
            &[
                ("reference-shape", &["bare_node", "node.output"]),
                (
                    "reference-shape",
                    &["too/many/slashes.x", "pipeline/node.output"],
                ),
            ],
        );
    }

    // -- cycles (3.3) -----------------------------------------------------------

    #[test]
    fn two_node_cycle_is_rejected_naming_both() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: a\n    out: [out_a]\n    in: [b.out_b]\n  - name: b\n    out: [out_b]\n    in: [a.out_a]\n",
        );
        assert_violations(&check_cycles(&p), &[("wiring-cycle", &["`a`", "`b`"])]);
    }

    #[test]
    fn diamond_is_accepted() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: a\n    out: [out]\n  - name: b\n    out: [out]\n    in: [a.out]\n  - name: c\n    out: [out]\n    in: [a.out]\n  - name: d\n    in: [b.out, c.out]\n",
        );
        assert_clean(&check_cycles(&p));
    }

    #[test]
    fn self_edge_is_a_cycle() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: a\n    out: [out]\n    in: [a.out]\n",
        );
        assert_violations(&check_cycles(&p), &[("wiring-cycle", &["`a`"])]);
    }

    // -- folders and duplicates (3.4) -------------------------------------------

    #[test]
    fn declared_node_without_folder_is_rejected_with_expected_path() {
        let scratch = Scratch::new("check-folder");
        scratch.write(
            "p.yaml",
            "nodes:\n  - name: billing\n    out: [usage_report]\n",
        );
        let scan = crate::scan::scan(scratch.path());
        assert_violations(
            &check_node_folders(&scan),
            &[("missing-node-folder", &["billing", "billing/"])],
        );
    }

    #[test]
    fn same_node_shared_across_pipelines_is_accepted() {
        let scratch = Scratch::new("check-shared");
        scratch.write("a.yaml", "nodes:\n  - name: vms\n    out: [vm_list]\n");
        scratch.write(
            "b.yaml",
            "nodes:\n  - name: vms\n    in: []\n    out: [vm_list]\n",
        );
        scratch.dir("vms");
        let scan = crate::scan::scan(scratch.path());
        assert_clean(&check_node_folders(&scan));
        assert_clean(&check_duplicate_nodes(&scan.pipelines[0]));
    }

    #[test]
    fn duplicate_node_within_one_file_is_rejected() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: vms\n    out: [a]\n  - name: vms\n    out: [b]\n",
        );
        assert_violations(
            &check_duplicate_nodes(&p),
            &[("duplicate-node-name", &["vms", "file"])],
        );
    }

    #[test]
    fn duplicate_declaration_reports_missing_folder_once() {
        let scratch = Scratch::new("check-folder-dedupe");
        scratch.write("p.yaml", "nodes:\n  - name: ghost\n  - name: ghost\n");
        let scan = crate::scan::scan(scratch.path());
        let folders = check_node_folders(&scan);
        assert_eq!(
            folders.len(),
            1,
            "one folder violation per name per file: {folders:?}"
        );
    }

    #[test]
    fn grammar_invalid_node_reports_grammar_and_folder_violations() {
        let scratch = Scratch::new("check-grammar-folder");
        scratch.write("p.yaml", "nodes:\n  - name: fetch-vms\n");
        let scan = crate::scan::scan(scratch.path());
        assert_violations(
            &check_node_folders(&scan),
            &[("missing-node-folder", &["fetch-vms"])],
        );
        assert_violations(
            &check_identifiers(&scan.pipelines[0]),
            &[("identifier-grammar", &["fetch-vms", IDENTIFIER_GRAMMAR])],
        );
    }

    // -- triggers (3.5) -----------------------------------------------------------

    #[test]
    fn unqualified_trigger_entry_teaches_the_qualified_form() {
        let p = pipeline(
            "p",
            "trigger:\n  publish: [ports.port_list]\nnodes:\n  - name: a\n",
        );
        assert_violations(
            &check_triggers(&p),
            &[(
                "trigger-unqualified",
                &["ports.port_list", "pipeline/node.output"],
            )],
        );
    }

    #[test]
    fn self_trigger_is_rejected() {
        let p = pipeline(
            "inventory",
            "trigger:\n  publish: [inventory/vms.vm_list]\nnodes:\n  - name: vms\n    out: [vm_list]\n",
        );
        assert_violations(
            &check_triggers(&p),
            &[("self-trigger", &["inventory", "self"])],
        );
    }

    #[test]
    fn external_trigger_entry_passes_on_syntax() {
        let p = pipeline(
            "openstack_usage",
            "trigger:\n  publish: [inventory/ports.port_list]\nnodes:\n  - name: a\n",
        );
        assert_clean(&check_triggers(&p));
    }

    #[test]
    fn malformed_qualified_trigger_entry_is_rejected() {
        let p = pipeline(
            "p",
            "trigger:\n  publish: [inventory/vms, other/pipeline/a.b.c]\nnodes:\n  - name: a\n",
        );
        assert_violations(
            &check_triggers(&p),
            &[
                ("trigger-entry-shape", &["inventory/vms"]),
                ("trigger-entry-shape", &["other/pipeline/a.b.c"]),
            ],
        );
    }

    // -- env-name safety (3.6) ----------------------------------------------------

    #[test]
    fn secret_named_out_is_rejected() {
        let p = pipeline("p", "nodes:\n  - name: a\n    secrets: [OUT]\n");
        assert_violations(
            &check_env_names(&p),
            &[("reserved-secret", &["OUT", "$OUT"])],
        );
    }

    #[test]
    fn secret_in_octo_namespace_is_rejected() {
        let p = pipeline(
            "p",
            "nodes:\n  - name: a\n    secrets: [OCTO_PARAM_month]\n",
        );
        assert_violations(&check_env_names(&p), &[("reserved-secret", &["OCTO_"])]);
    }

    #[test]
    fn secret_named_in_is_rejected() {
        let p = pipeline("p", "nodes:\n  - name: a\n    secrets: [IN]\n");
        assert_violations(&check_env_names(&p), &[("reserved-secret", &["IN"])]);
    }

    #[test]
    fn param_secret_overlap_is_rejected() {
        let p = pipeline(
            "p",
            "params: [month]\nnodes:\n  - name: a\n    secrets: [month]\n",
        );
        assert_violations(
            &check_env_names(&p),
            &[("param-secret-overlap", &["month"])],
        );
    }

    #[test]
    fn duplicate_param_and_duplicate_secret_are_rejected_once_each() {
        let p = pipeline(
            "p",
            "params: [month, month]\nnodes:\n  - name: a\n    secrets: [TOKEN, TOKEN]\n",
        );
        assert_violations(
            &check_env_names(&p),
            &[
                ("duplicate-param", &["month"]),
                ("duplicate-secret", &["TOKEN"]),
            ],
        );
    }

    #[test]
    fn well_named_params_and_secrets_pass() {
        let p = pipeline(
            "p",
            "params: [month]\nnodes:\n  - name: a\n    secrets: [OS_TOKEN, DEPLOY_OUT]\n",
        );
        assert_clean(&check_env_names(&p));
    }

    // -- grammar on typed-model names (3.7) ---------------------------------------

    #[test]
    fn kebab_node_name_is_rejected_naming_identifier_and_grammar() {
        let p = pipeline("p", "nodes:\n  - name: fetch-vms\n");
        assert_violations(
            &check_identifiers(&p),
            &[("identifier-grammar", &["fetch-vms", IDENTIFIER_GRAMMAR])],
        );
    }

    #[test]
    fn invalid_names_each_get_their_own_violation() {
        let p = pipeline(
            "p",
            "params: [bad-param]\nnodes:\n  - name: ok_node\n    out: [bad.out]\n    secrets: [BAD-SECRET]\n    in:\n      - from: good/thing.list\n        as: not-an-edge\n",
        );
        let violations = check_identifiers(&p);
        let rules: Vec<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
        assert_eq!(rules, vec!["identifier-grammar"; 4]);
        let messages: Vec<&str> = violations.iter().map(|v| v.message.as_str()).collect();
        let joined = messages.join(" | ");
        for name in ["bad-param", "bad.out", "BAD-SECRET", "not-an-edge"] {
            assert!(
                joined.contains(name),
                "each invalid name must be named: {joined}"
            );
        }
    }

    // -- whole-project composition --------------------------------------------------

    #[test]
    fn check_project_composes_all_checks() {
        let scratch = Scratch::new("check-project");
        scratch.write(
            "p.yaml",
            "params: [dup, dup]\nnodes:\n  - name: ghost\n    in: [nobody.out]\n",
        );
        let scan = crate::scan::scan(scratch.path());
        let violations = check_project(&scan);
        let rules: Vec<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
        assert_eq!(
            rules,
            ["duplicate-param", "unresolved-input", "missing-node-folder"],
            "all applicable rules report in one run: {violations:?}"
        );
    }
}
