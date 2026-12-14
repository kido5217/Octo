//! Project discovery (design D-5): depth-1 `*.yaml` files in the project root
//! are the pipeline files; everything else on disk is not scanned. The check
//! is read-only end to end (spec: validation is read-only).

use std::path::{Path, PathBuf};

use crate::model::{self, PipelineFile};
use crate::refs::IDENTIFIER_GRAMMAR;
use crate::report::Violation;

/// One pipeline file that parsed (phase 1 clean) and joined the project graph.
#[derive(Debug)]
pub struct ParsedPipeline {
    /// File name relative to the project root, e.g. `openstack_usage.yaml`.
    pub file_name: String,
    /// Pipeline name = the file stem.
    pub pipeline_name: String,
    pub model: PipelineFile,
}

/// What one scan of a project root found.
#[derive(Debug)]
pub struct Scan {
    pub root: PathBuf,
    /// Files that parsed, sorted by file name (spec: file-sorted order).
    pub pipelines: Vec<ParsedPipeline>,
    /// Phase-1 violations and discovery findings; phase 2 appends its own.
    pub violations: Vec<Violation>,
}

impl Scan {
    /// The folder Octo expects for a node name (D4: node dirs are named by node).
    pub fn node_folder(&self, node_name: &str) -> PathBuf {
        self.root.join(node_name)
    }
}

/// Scan `root` for pipeline files and parse each (phase 1). An empty project
/// is itself a teachful violation, not an error from the filesystem.
pub fn scan(root: &Path) -> Scan {
    let mut violations = Vec::new();
    let entries = discover(root, &mut violations);
    if entries.is_empty() && violations.is_empty() {
        violations.push(Violation::new(
            ".",
            "empty-project",
            format!(
                "no pipeline files found: an Octo project keeps its `*.yaml` pipeline files \
                 directly at the project root — `{}` has none",
                root.display()
            ),
        ));
        return Scan {
            root: root.to_path_buf(),
            pipelines: Vec::new(),
            violations,
        };
    }

    let mut pipelines = Vec::new();
    for (file_name, path) in entries {
        // A pipeline is named by its file stem; an invalid stem can never be
        // referenced as `pipeline/node.output`, but the file is still parsed
        // so its other problems surface in the same run.
        let pipeline_name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !crate::refs::is_identifier(&pipeline_name) {
            violations.push(
                Violation::new(
                    &file_name,
                    "identifier-grammar",
                    format!(
                        "pipeline name `{pipeline_name}` does not match the required grammar \
                     {IDENTIFIER_GRAMMAR} — a pipeline is named by its file stem, and a dot or \
                     dash would break `pipeline/node.output` references",
                    ),
                )
                .in_context("pipeline name (file stem)"),
            );
        }
        match std::fs::read_to_string(&path) {
            Err(error) => violations.push(
                Violation::new(
                    &file_name,
                    "unreadable",
                    format!("cannot read the file: {error}"),
                )
                .hint("validate reads the project root's `*.yaml` files; fix the file or its permissions"),
            ),
            Ok(text) => match model::parse_pipeline(&file_name, &text) {
                Ok(model) => pipelines.push(ParsedPipeline {
                    file_name,
                    pipeline_name,
                    model,
                }),
                Err(errors) => violations.extend(errors),
            },
        }
    }

    Scan {
        root: root.to_path_buf(),
        pipelines,
        violations,
    }
}

/// Depth-1 `*.yaml` files, sorted by file name. `.yml` is deliberately not a
/// pipeline extension in v1 (design risk note — keeps the empty-project
/// message teachful); directories and `.yaml`-named files without a stem are
/// not pipelines. A directory that cannot be read is reported (`unreadable`),
/// never silently reshaped into the empty-project message.
fn discover(root: &Path, violations: &mut Vec<Violation>) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) => {
            violations.push(Violation::new(
                ".",
                "unreadable",
                format!(
                    "cannot read the project root `{}`: {e} — check the directory exists and \
                     is readable",
                    root.display()
                ),
            ));
            return found;
        }
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".yaml") || name == ".yaml" {
            continue;
        }
        let path = entry.path();
        // A broken symlink (or any entry whose metadata cannot be read) is
        // named, not dropped — silence would hide a pipeline that never
        // loads. A directory named `*.yaml` stays a non-pipeline.
        match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => found.push((name, path)),
            Ok(_) => {}
            Err(e) => violations.push(
                Violation::new(
                    &name,
                    "unreadable",
                    format!(
                        "cannot read `{name}`: {e} — a pipeline entry must be a readable \
                         regular file (this looks like a broken symlink)",
                    ),
                )
                .hint("validate reads the project root's `*.yaml` files; fix the file or its permissions"),
            ),
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::Scratch;

    const ONE_NODE: &str = "nodes:\n  - name: a\n";

    #[test]
    fn root_yaml_files_are_found_and_sorted() {
        let scratch = Scratch::new("found");
        scratch.write("zeta.yaml", ONE_NODE);
        scratch.write("alpha.yaml", ONE_NODE);
        let scan = scan(scratch.path());
        assert_eq!(scan.violations, Vec::new());
        let names: Vec<&str> = scan
            .pipelines
            .iter()
            .map(|p| p.file_name.as_str())
            .collect();
        assert_eq!(names, ["alpha.yaml", "zeta.yaml"]);
        assert_eq!(scan.pipelines[0].pipeline_name, "alpha");
    }

    #[test]
    fn dangling_symlink_named_yaml_is_reported_not_dropped() {
        let scratch = Scratch::new("scan-dangling");
        std::os::unix::fs::symlink(
            scratch.path().join("nowhere.yaml"),
            scratch.path().join("ghost.yaml"),
        )
        .expect("create dangling symlink");
        scratch.write("real.yaml", "nodes:\n  - name: a\n");
        std::fs::create_dir(scratch.path().join("ghost2.yaml")).expect("dir named .yaml");
        let scan = crate::scan::scan(scratch.path());
        let rules: Vec<&str> = scan.violations.iter().map(|v| v.rule.as_str()).collect();
        assert_eq!(rules, ["unreadable"], "{:?}", scan.violations);
        assert_eq!(scan.violations[0].file, "ghost.yaml");
        assert!(
            scan.violations[0].message.contains("symlink"),
            "must say what it looks like: {}",
            scan.violations[0].message
        );
        // The real pipeline still loads; the directory named *.yaml stays skipped.
        assert_eq!(scan.pipelines.len(), 1);
    }

    #[test]
    fn unreadable_root_is_unreadable_never_empty() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("scan-unreadable");
        std::fs::set_permissions(scratch.path(), std::fs::Permissions::from_mode(0o000))
            .expect("drop read permission");
        let scan = crate::scan::scan(scratch.path());
        std::fs::set_permissions(scratch.path(), std::fs::Permissions::from_mode(0o755))
            .expect("restore permission");
        let rules: Vec<&str> = scan.violations.iter().map(|v| v.rule.as_str()).collect();
        assert_eq!(
            rules,
            ["unreadable"],
            "must not claim an empty project: {:?}",
            scan.violations
        );
    }

    #[test]
    fn nested_yaml_is_ignored() {
        let scratch = Scratch::new("nested");
        scratch.write("alpha.yaml", ONE_NODE);
        // A node-directory config that would fail pipeline schema validation.
        scratch.dir("a");
        scratch.write("a/config.yaml", "deps: [circular]\n");
        let scan = scan(scratch.path());
        assert_eq!(scan.pipelines.len(), 1, "only the root file is a pipeline");
        assert_eq!(scan.violations, Vec::new());
    }

    #[test]
    fn empty_project_yields_the_single_teachful_violation() {
        let scratch = Scratch::new("empty");
        let scan = scan(scratch.path());
        assert!(scan.pipelines.is_empty());
        assert_eq!(scan.violations.len(), 1);
        let violation = &scan.violations[0];
        assert_eq!(violation.rule, "empty-project");
        assert!(violation.message.contains("no pipeline files"));
        assert!(violation.message.contains("*.yaml"));
        assert!(violation.message.contains("project root"));
    }

    #[test]
    fn dotted_file_stem_is_flagged_but_still_parsed() {
        let scratch = Scratch::new("dotted");
        scratch.write("openstack.usage.yaml", ONE_NODE);
        let scan = scan(scratch.path());
        assert_eq!(
            scan.pipelines.len(),
            1,
            "the file is still checked for other faults"
        );
        let violation = &scan.violations[0];
        assert_eq!(violation.rule, "identifier-grammar");
        assert!(violation.message.contains("openstack.usage"));
    }

    #[test]
    fn unparseable_file_does_not_abort_the_other_files() {
        let scratch = Scratch::new("partial");
        scratch.write("good.yaml", ONE_NODE);
        scratch.write("evil.yaml", "deps: []\nnodes: []\n");
        let scan = scan(scratch.path());
        assert_eq!(scan.pipelines.len(), 1);
        assert_eq!(scan.violations.len(), 1);
        assert_eq!(scan.violations[0].file, "evil.yaml");
        assert!(scan.violations[0].location.is_some());
    }
}
