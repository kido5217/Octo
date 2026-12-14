//! Octo — personal data-pipeline orchestrator.
//!
//! v1 command surface (IDEA.md D22): `octo` alone prints the version; the
//! five verbs (`validate`, `run`, `runs`, `logs`, `retry`) join as
//! subcommands, starting here with `validate`.

mod checks;
mod model;
mod refs;
mod report;
mod scan;
#[cfg(test)]
mod testutil;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "octo",
    version = env!("CARGO_PKG_VERSION"),
    about = "Octo — personal data-pipeline orchestrator"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Check all pipeline files at the project root (the current directory)
    /// against the Octo contract: schema, wiring, references, folders.
    /// Read-only. Exit 0 when clean, 1 when anything is wrong.
    Validate,
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        None => println!("octo {}", env!("CARGO_PKG_VERSION")),
        Some(Command::Validate) => std::process::exit(validate()),
    }
}

/// `octo validate` (task 4.2): scan the current directory as the project
/// root, run every check, render one sorted report. Read-only — writes
/// nothing, works with or without `.octo/`.
fn validate() -> i32 {
    let root = match std::env::current_dir() {
        Ok(root) => root,
        Err(e) => {
            eprintln!("octo: cannot read the current directory: {e}");
            return 2;
        }
    };
    let scan = scan::scan(&root);
    let mut violations = scan.violations.clone();
    violations.extend(checks::check_project(&scan));

    if violations.is_empty() {
        let nodes = scan
            .pipelines
            .iter()
            .map(|p| p.model.nodes.len())
            .sum::<usize>();
        println!(
            "octo validate: no violations — {} pipeline file(s), {} node declaration(s) \
             checked from {}.",
            scan.pipelines.len(),
            nodes,
            root.display()
        );
        0
    } else {
        print!("{}", report::render(&violations));
        1
    }
}
