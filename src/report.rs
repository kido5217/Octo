//! The single error model (design D-4) and its deterministic, teaching-first
//! rendering (D22): every violation names file, location, rule, and what a
//! correct declaration looks like; one report is complete and sorted.

use std::fmt;

/// One contract violation.
///
/// `location` carries line/column for phase-1 (parse) errors taken from
/// serde_norway's `Location`; phase-2 domain errors carry their position as
/// `context` (node, entry, or key path) — both forms satisfy the spec's
/// "file and location (node, entry, or key path)".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// Pipeline file the violation was found in, relative to the project root
    /// (`"."` for whole-project findings such as the empty project).
    pub file: String,
    /// 1-based line and column, when known.
    pub location: Option<(usize, usize)>,
    /// Node / entry / key-path context, when known.
    pub context: Option<String>,
    /// Stable kebab-case rule id (e.g. `edge-name-collision`).
    pub rule: String,
    /// What is wrong.
    pub message: String,
    /// How to fix it; pre-filled from the per-rule table below.
    pub hint: Option<String>,
}

impl Violation {
    pub fn new(file: impl Into<String>, rule: &str, message: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            location: None,
            context: None,
            hint: default_hint(rule).map(str::to_owned),
            rule: rule.to_owned(),
            message: message.into(),
        }
    }

    pub fn at(mut self, line: usize, column: usize) -> Self {
        self.location = Some((line, column));
        self
    }

    pub fn in_context(mut self, context: impl fmt::Display) -> Self {
        self.context = Some(context.to_string());
        self
    }

    /// Replace the per-rule default hint (used when the message already teaches
    /// the fix itself).
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// Teaching hint per rule, shown under the violation line. Rules whose custom
/// message already carries the corrected shape are deliberately absent.
fn default_hint(rule: &str) -> Option<&'static str> {
    Some(match rule {
        "unknown-field" => {
            "keys outside the schema are rejected — and there is no `deps:` key anywhere: \
             `in:`/`out:` wiring is the only way to express dependencies"
        }
        "missing-field" => "add the required key",
        "invalid-type" => {
            "check the shape: mappings are `{...}`, lists are `[...]`, names are plain strings"
        }
        "yaml-syntax" => "the file is not valid YAML — check indentation and quoting",
        "multi-document" => {
            "one pipeline per file — an Octo pipeline file holds exactly one YAML document"
        }
        "duplicate-key" => "each key may appear once",
        "unreadable" => "fix the file or its permissions",
        "params-shape" => "params are a sequence of bare names: `params: [month]`",
        "out-entry-shape" => "outputs are plain names: `out: [vm_list]`",
        "publish-shape" => "trigger entries are a list: `publish: [pipeline/node.output]`",
        "retry-shape" => {
            "`retry: {count: 3, backoff: 5m}` — both keys or neither; values are free-form"
        }
        "input-entry-shape" => "an input is a `node.output` string or a `from:`/`as:` mapping",
        "empty-nodes" => "add at least one node under `nodes:`",
        "identifier-grammar" => {
            "names match [A-Za-z_][A-Za-z0-9_]* — letters, digits, underscores, no leading digit"
        }
        "unresolved-input" => {
            "point the input at a declared output: the producer node must list it under `out:`"
        }
        "reference-shape" => {
            "in-pipeline references are `node.output`; cross-pipeline references are `pipeline/node.output`"
        }
        "edge-name-collision" => "rename one of the colliding inputs with `as: <edge_name>`",
        "wiring-cycle" => "inputs must form a DAG — remove one edge in the cycle",
        "duplicate-node-name" => "declare each node once per pipeline file",
        "missing-node-folder" => {
            "create the directory — node folders are named by node, directly at the project root"
        }
        "trigger-entry-shape" => "a trigger entry is `pipeline/node.output`",
        "reserved-secret" => {
            "rename the secret — `IN` and `OUT` are the engine's directory variables and `OCTO_` is the engine's prefix"
        }
        "duplicate-secret" => "declare each secret once per node",
        "duplicate-param" => "declare each param once per pipeline",
        "param-secret-overlap" => "a name is either a param or a secret, not both",
        _ => return None,
    })
}

/// Sort key: file, then location (unlocated findings follow the located ones
/// in their file), then rule (design D-4 — deterministic, complete reports).
fn sort_key(v: &Violation) -> (&str, (usize, usize), &str) {
    (
        &v.file,
        v.location.unwrap_or((usize::MAX, usize::MAX)),
        &v.rule,
    )
}

/// Render every violation in the deterministic order, one block each:
/// `<file>[:line:col] [rule] message` then `in <context>` and `hint: ...`.
pub fn render(violations: &[Violation]) -> String {
    let mut sorted: Vec<&Violation> = violations.iter().collect();
    sorted.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
    let mut out = String::new();
    for v in sorted {
        match v.location {
            Some((line, column)) => {
                out.push_str(&format!(
                    "{}:{}:{} [{}] {}\n",
                    v.file, line, column, v.rule, v.message
                ));
            }
            None => {
                out.push_str(&format!("{} [{}] {}\n", v.file, v.rule, v.message));
            }
        }
        if let Some(context) = &v.context {
            out.push_str(&format!("    in {context}\n"));
        }
        if let Some(hint) = &v.hint {
            out.push_str(&format!("    hint: {hint}\n"));
        }
    }
    // Closing count: the report declares itself complete.
    match violations.len() {
        1 => out.push_str("1 violation\n"),
        count => out.push_str(&format!("{count} violations\n")),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(file: &str, location: Option<(usize, usize)>, rule: &str, message: &str) -> Violation {
        let mut violation = Violation::new(file, rule, message);
        violation.location = location;
        violation
    }

    #[test]
    fn renders_file_location_rule_in_order() {
        // Two files, three violations between them (the spec's scenario):
        // file-sorted, then by location, then by rule.
        let violations = vec![
            v("b.yaml", None, "unresolved-input", "third"),
            v("a.yaml", Some((7, 5)), "identifier-grammar", "second"),
            v("a.yaml", Some((2, 1)), "unknown-field", "first"),
        ];
        let rendered = render(&violations);
        let first = rendered.find("first").unwrap();
        let second = rendered.find("second").unwrap();
        let third = rendered.find("third").unwrap();
        assert!(
            first < second && second < third,
            "rendered out of order: {rendered}"
        );
        assert!(rendered.contains("a.yaml:2:1 [unknown-field] first"));
        assert!(rendered.contains("a.yaml:7:5 [identifier-grammar] second"));
        assert!(rendered.contains("b.yaml [unresolved-input] third"));
    }

    #[test]
    fn same_location_sorts_by_rule() {
        let rendered = render(&[
            v("a.yaml", Some((3, 1)), "missing-field", "later"),
            v("a.yaml", Some((3, 1)), "invalid-type", "earlier"),
        ]);
        assert!(
            rendered.find("earlier").unwrap() < rendered.find("later").unwrap(),
            "rendered out of order: {rendered}"
        );
    }

    #[test]
    fn context_and_hint_render_under_the_violation() {
        let rendered =
            render(
                &[Violation::new("a.yaml", "wiring-cycle", "cycle here").in_context("node `a`")],
            );
        assert!(rendered.contains("a.yaml [wiring-cycle] cycle here\n    in node `a`\n"));
        assert!(rendered.contains("hint: inputs must form a DAG"));
    }

    #[test]
    fn every_tabulated_rule_renders_its_hint() {
        // The hint table and the rules the code emits must not drift apart.
        for rule in [
            "unknown-field",
            "missing-field",
            "invalid-type",
            "yaml-syntax",
            "multi-document",
            "duplicate-key",
            "unreadable",
            "params-shape",
            "out-entry-shape",
            "publish-shape",
            "retry-shape",
            "input-entry-shape",
            "trigger-entry-shape",
            "empty-nodes",
            "identifier-grammar",
            "unresolved-input",
            "reference-shape",
            "edge-name-collision",
            "wiring-cycle",
            "duplicate-node-name",
            "missing-node-folder",
            "duplicate-secret",
            "reserved-secret",
            "duplicate-param",
            "param-secret-overlap",
        ] {
            assert!(default_hint(rule).is_some(), "rule `{rule}` lost its hint");
        }
        assert!(default_hint("no-such-rule").is_none());
        assert!(
            render(&[Violation::new("a.yaml", "multi-document", "one per file")])
                .contains("exactly one YAML document")
        );
    }

    #[test]
    fn report_ends_with_a_complete_count() {
        assert_eq!(
            render(&[v("a.yaml", None, "wiring-cycle", "one")])
                .lines()
                .last(),
            Some("1 violation")
        );
        assert_eq!(
            render(&[
                v("a.yaml", None, "wiring-cycle", "one"),
                v("b.yaml", None, "wiring-cycle", "two"),
            ])
            .lines()
            .last(),
            Some("2 violations")
        );
    }
}
