use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use forge_tools::{
    automerge, crate_check, diag, domains, drift, gates, hook, journal, models, util,
};

#[derive(Parser)]
#[command(
    name = "forge-tools",
    version,
    about = "Deterministic Rust tooling for rust-forge"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Summarize cargo --message-format=json output read from stdin.
    Diag,
    /// Run cargo quality gates.
    Gates {
        #[arg(value_enum)]
        level: gates::Level,
    },
    /// Verify a crate against crates.io.
    CrateCheck { name: String },
    /// Detect project domains from dependencies.
    Domains,
    /// Compare the crate versions domain skills were verified against with crates.io.
    Drift {
        /// Print a JSON array instead of lines.
        #[arg(long)]
        json: bool,
        /// Write one update PRD per BREAKING pair into this directory.
        #[arg(long, value_name = "DIR")]
        write_prd: Option<PathBuf>,
    },
    /// Check whether an automatic change may be merged automatically.
    AutomergeCheck {
        #[arg(long)]
        base: String,
        #[arg(long)]
        head: String,
        #[arg(long, value_enum)]
        kind: automerge::Kind,
    },
    /// Claude Code hook handlers (hook JSON on stdin).
    Hook {
        #[arg(value_enum)]
        event: hook::Event,
    },
    /// Model tier switching for the plugin's agents.
    Models {
        #[command(subcommand)]
        command: ModelsCmd,
    },
    /// Self-improvement journal.
    Journal {
        #[command(subcommand)]
        command: JournalCmd,
    },
}

#[derive(Subcommand)]
enum JournalCmd {
    /// Aggregate journal events by (event, key).
    Summary {
        /// Only events of the last this many days.
        #[arg(long, default_value_t = 30)]
        since: u64,
        /// Print JSON instead of a Markdown table.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ModelsCmd {
    /// Set the model of the strong-tier agents.
    Set {
        #[arg(long, value_enum)]
        strong: models::Strong,
        #[arg(long, default_value = ".")]
        plugin_root: PathBuf,
    },
}

fn stdin() -> Result<String> {
    let mut s = String::new();
    std::io::stdin()
        .read_to_string(&mut s)
        .context("reading stdin")?;
    Ok(s)
}

fn run() -> Result<i32> {
    let cli = Cli::parse();
    match cli.command {
        Cmd::Diag => {
            let summary = diag::summarize(&stdin()?);
            print!("{}", summary.text);
            Ok(summary.exit_code())
        }
        Cmd::Gates { level } => {
            let dir = std::env::current_dir().context("reading current directory")?;
            let report = gates::run(level, &dir)?;
            print!("{}", report.text);
            Ok(report.exit_code)
        }
        Cmd::CrateCheck { name } => {
            let today = i64::try_from(util::unix_ts() / 86_400).unwrap_or(0);
            let dir = std::env::current_dir().unwrap_or_default();
            let report = crate_check::check_and_record(
                &name,
                &crate_check::UreqClient,
                today,
                &dir,
                &journal::Journal::from_env(),
            );
            print!("{}", report.text);
            Ok(report.verdict.exit_code())
        }
        Cmd::Domains => {
            let dir = std::env::current_dir().context("reading current directory")?;
            print!("{}", domains::run(&dir)?);
            Ok(0)
        }
        Cmd::Drift { json, write_prd } => {
            let dir = std::env::current_dir().context("reading current directory")?;
            let report = drift::run(&dir, &crate_check::UreqClient, json, write_prd.as_deref())?;
            print!("{}", report.text);
            Ok(report.exit_code)
        }
        Cmd::AutomergeCheck { base, head, kind } => {
            let dir = std::env::current_dir().context("reading current directory")?;
            match automerge::check(&dir, &base, &head, kind) {
                Ok(outcome) => {
                    print!("{}", outcome.text());
                    Ok(outcome.exit_code())
                }
                Err(e) => {
                    eprintln!("forge-tools automerge-check: {e:#}");
                    Ok(2)
                }
            }
        }
        Cmd::Hook { event } => {
            // A hook must never break the session: errors become a silent exit 0.
            let input = stdin().unwrap_or_default();
            match hook::handle(event, &input) {
                Ok(out) => print!("{out}"),
                Err(e) => eprintln!("forge-tools hook: {e:#}"),
            }
            Ok(0)
        }
        Cmd::Models {
            command:
                ModelsCmd::Set {
                    strong,
                    plugin_root,
                },
        } => {
            print!("{}", models::set(&plugin_root, strong)?);
            Ok(0)
        }
        Cmd::Journal {
            command: JournalCmd::Summary { since, json },
        } => {
            let j = journal::Journal::from_env();
            let path = j.path().context(
                "journal disabled: set CLAUDE_PLUGIN_DATA or FORGE_JOURNAL_PATH (and not FORGE_JOURNAL=0)",
            )?;
            print!("{}", journal::summary(path, since, util::unix_ts(), json));
            Ok(0)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(e) => {
            eprintln!("forge-tools: {e:#}");
            ExitCode::from(1)
        }
    }
}
