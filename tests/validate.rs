//! End-to-end tests for `octo validate` against the real binary (tasks
//! 4.2, 4.3, 5.1). The happy-path fixture is IDEA.md's canonical example
//! pipeline (in its D18/D20/D23-corrected forms) — the document the parser
//! is written against must itself validate clean.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Self-contained scratch project (integration tests cannot reach the
/// binary's internal testutil module).
struct Project {
    dir: PathBuf,
}

impl Project {
    fn new(name: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("octo-it-{name}-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch project");
        Self { dir }
    }

    fn write(&self, name: &str, content: &str) {
        std::fs::write(self.dir.join(name), content).expect("write fixture file");
    }

    fn dir(&self, name: &str) {
        std::fs::create_dir_all(self.dir.join(name)).expect("create fixture folder");
    }

    /// Run a built octo binary with the project as the current directory.
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_octo"))
            .args(args)
            .current_dir(&self.dir)
            .output()
            .expect("run octo")
    }

    fn validate(&self) -> (i32, String, String) {
        let out = self.run(&["validate"]);
        (
            out.status.code().expect("octo exits with a code"),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// IDEA.md's canonical example pipeline, byte-faithful (nodes `vms`,
/// `ports`, `billing`, its `retry`, its `secrets`, its cross-pipeline `as:`
/// rename), plus the `inventory` pipeline that reuses the shared node
/// folders (D19). Checked into `tests/fixtures/openstack_usage/` (task 5.1)
/// so CI checkouts validate the same bytes; node folders carry `.gitkeep`
/// placeholders because git cannot store empty directories.
fn fixture_source() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/openstack_usage")
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("copy target dir");
    for entry in std::fs::read_dir(from).expect("read fixture dir") {
        let entry = entry.expect("fixture entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("entry type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy fixture file");
        }
    }
}

fn idea_example(project: &Project) {
    copy_tree(&fixture_source(), &project.dir);
    let folders = std::fs::read_dir(fixture_source())
        .expect("fixture dir")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .count();
    assert_eq!(folders, 4, "fixture must ship its four node folders");
}

/// The checked-in fixture validates clean straight from a fresh copy outside
/// the source tree (tasks 5.1/5.2: works on a CI checkout's bytes).
#[test]
fn checked_in_fixture_validates_from_a_copy_outside_the_tree() {
    let project = Project::new("checked-in");
    idea_example(&project);
    let (code, stdout, stderr) = project.validate();
    assert_eq!(code, 0, "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("no violations"), "stdout: {stdout}");
}

#[test]
fn idea_example_pipeline_validates_clean() {
    let project = Project::new("idea");
    idea_example(&project);
    let (code, stdout, stderr) = project.validate();
    assert_eq!(code, 0, "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("no violations"), "stdout: {stdout}");
    assert!(stdout.contains("2 pipeline file(s)"), "stdout: {stdout}");
    assert!(stdout.contains("6 node declaration(s)"), "stdout: {stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
}

#[test]
fn a_clean_project_reports_counts_and_exits_zero() {
    let project = Project::new("clean");
    project.write("solo.yaml", "nodes:\n  - name: only\n    out: [thing]\n");
    project.dir("only");
    let (code, stdout, stderr) = project.validate();
    assert_eq!(code, 0, "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("1 pipeline file(s)"), "stdout: {stdout}");
}

/// One file carrying three violations of different kinds plus a second file
/// with a schema violation: all reported in one run, sorted by file path,
/// with located violations in line order and exit code 1 (spec: multiple
/// violations scenario).
#[test]
fn all_violations_report_in_one_run_sorted() {
    let project = Project::new("broken");
    project.write(
        "a.yaml",
        "nodes:\n  - name: broken-node\n    in: [ghost.out]\n",
    );
    project.write("b.yaml", "nodes:\n  - name: ok_node\n    iamge: alpine\n");
    project.dir("ok_node");

    let (code, stdout, stderr) = project.validate();
    assert_eq!(code, 1, "stdout: {stdout}");
    assert!(stderr.is_empty(), "violations print to stdout: {stderr}");

    // Report order: a.yaml before b.yaml. Within a.yaml all three phase-2
    // violations are unlocated (phase 2 knows names, not lines), so the
    // tie-break is the rule id: identifier-grammar, missing-node-folder,
    // unresolved-input.
    let position = |needle: &str| {
        stdout
            .find(needle)
            .unwrap_or_else(|| panic!("missing {needle:?} in:\n{stdout}"))
    };
    let pos_grammar = position("identifier-grammar");
    let pos_folder = position("has no folder");
    let pos_input = position("does not resolve");
    let pos_schema = position("unknown-field");
    assert!(
        pos_grammar < pos_folder && pos_folder < pos_input,
        "a.yaml violations in rule order:\n{stdout}"
    );
    assert!(pos_folder < pos_schema, "a.yaml before b.yaml:\n{stdout}");
    assert!(
        stdout.contains("3:5"),
        "located schema error shows line:col:\n{stdout}"
    );
    assert!(
        stdout.contains("4 violations"),
        "summary counts all:\n{stdout}"
    );
}

#[test]
fn empty_project_reports_one_teachful_violation_and_exits_one() {
    let project = Project::new("empty");
    let (code, stdout, stderr) = project.validate();
    assert_eq!(code, 1);
    assert!(stderr.is_empty(), "stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        stdout.contains("no pipeline files") && stdout.contains("*.yaml"),
        "must teach the layout:\n{stdout}"
    );
    assert!(
        stdout.contains("1 violation"),
        "singular summary:\n{stdout}"
    );
    // The report names the project root it scanned.
    assert!(
        stdout.contains(&project.dir.display().to_string()),
        "names the scanned root:\n{stdout}"
    );
    assert_eq!(lines.last().map(|l| l.trim()), Some("1 violation"));
}

#[test]
fn unparseable_file_is_reported_and_other_files_still_checked() {
    let project = Project::new("mixed");
    project.write("good.yaml", "nodes:\n  - name: only\n    out: [thing]\n");
    project.dir("only");
    project.write("bad.yaml", "nodes:\n  - name: a\n   bad indent: [\n");
    let (code, stdout, _) = project.validate();
    assert_eq!(code, 1);
    assert!(
        stdout.contains("bad.yaml"),
        "syntax error reported:\n{stdout}"
    );
    // good.yaml was still checked: its node folder exists, so no further
    // violations — and no panic, and no claim of being clean.
    assert!(!stdout.contains("no violations"));
}

#[test]
fn bare_octo_prints_version_and_exits_zero() {
    let project = Project::new("version");
    let out = project.run(&[]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("octo"), "stdout: {stdout}");
    assert!(stdout.contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn validate_rejects_positional_arguments_with_usage_error() {
    let project = Project::new("args");
    let out = project.run(&["validate", "extra.yaml"]);
    assert_eq!(out.status.code(), Some(2), "clap usage error exit code");
}

#[test]
fn duplicate_key_is_reported_as_duplicate_key_not_syntax() {
    let project = Project::new("dupkey");
    project.write("a.yaml", "nodes:\n  - name: a\n    name: b\n");
    let (code, stdout, _) = project.validate();
    assert_eq!(code, 1);
    assert!(stdout.contains("duplicate-key"), "rule must fire: {stdout}");
    assert!(
        !stdout.contains("not valid YAML"),
        "valid YAML must not get the syntax hint: {stdout}"
    );
}

#[test]
fn validate_never_writes_anything() {
    let project = Project::new("readonly");
    idea_example(&project);
    let before = tree(&project.dir);
    let (code, _, _) = project.validate();
    assert_eq!(code, 0);
    assert_eq!(
        tree(&project.dir),
        before,
        "validate must not touch the tree"
    );
}

fn tree(dir: &Path) -> Vec<(String, u64)> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let entry = entry.expect("entry");
        let size = entry.metadata().expect("metadata").len();
        entries.push((entry.file_name().to_string_lossy().into_owned(), size));
    }
    entries.sort();
    entries
}
