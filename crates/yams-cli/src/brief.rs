use std::ffi::OsString;

use clap::Parser;
use yams_core::{ExitCode, TerminalText, sanitize_terminal};
use yams_wiki::{BriefError, BriefOptions, DEFAULT_BRIEF_BYTES, brief_wiki};

use crate::{DirectCompletion, DirectOperation, DirectRequest, ParseOutcome};

#[derive(Parser)]
#[command(
    name = "yams brief",
    about = "Pack repository memory into bounded context without a model or index"
)]
struct BriefArgs {
    /// Exact page slugs in priority order. Omit for current pages, project state first.
    #[arg(value_name = "SLUG")]
    slugs: Vec<String>,
    /// Target another project.
    #[arg(long, value_name = "PATH")]
    project: Option<std::path::PathBuf>,
    /// Maximum UTF-8 bytes of brief text, including headings and footer (256–65536).
    #[arg(long, default_value_t = DEFAULT_BRIEF_BYTES)]
    max_bytes: usize,
    /// Emit the brief text and counts in a JSON envelope; envelope overhead is outside the budget.
    #[arg(long)]
    json: bool,
}

pub(crate) fn parse(raw: &[OsString]) -> ParseOutcome {
    let args = match BriefArgs::try_parse_from(raw.iter().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            return ParseOutcome::Completion(DirectCompletion {
                exit_code: if error.exit_code() == 0 {
                    ExitCode::Ok
                } else {
                    ExitCode::Usage
                },
                stdout: if error.exit_code() == 0 {
                    sanitize_terminal(&error.to_string(), TerminalText::Multiline).into_owned()
                } else {
                    String::new()
                },
                stderr: if error.exit_code() == 0 {
                    String::new()
                } else {
                    sanitize_terminal(&error.to_string(), TerminalText::Multiline).into_owned()
                },
            });
        }
    };
    if !(yams_wiki::MIN_BRIEF_BYTES..=yams_wiki::MAX_BRIEF_BYTES).contains(&args.max_bytes) {
        return ParseOutcome::Completion(failure(BriefError::InvalidBudget, args.json));
    }
    if args
        .slugs
        .iter()
        .any(|slug| !yams_core::is_valid_slug(slug))
    {
        return ParseOutcome::Completion(failure(BriefError::InvalidSlug, args.json));
    }
    ParseOutcome::Request(DirectRequest {
        operation: DirectOperation::Brief,
        project: args.project,
        query: None,
        k: 5,
        requested_k: "5".into(),
        json: args.json,
        full: false,
        no_gate: false,
        explain: false,
        min_score: None,
        max_gap: None,
        brief: Some(BriefOptions {
            max_bytes: args.max_bytes,
            slugs: args.slugs,
        }),
    })
}

pub(crate) fn execute(request: DirectRequest) -> DirectCompletion {
    let project = request
        .project
        .expect("brief resolves its project before execution");
    let options = request.brief.unwrap_or_default();
    match brief_wiki(&project.join(".agents/memory"), &options) {
        Ok(report) => {
            let stderr = if request.json {
                String::new()
            } else {
                report
                    .isolation_note
                    .as_ref()
                    .map(|note| {
                        format!(
                            "brief read without isolation: {}\n",
                            sanitize_terminal(note, TerminalText::Inline)
                        )
                    })
                    .unwrap_or_default()
            };
            let stdout = if request.json {
                crate::args::compact_json_line(&serde_json::json!({"ok": true, "brief": report}))
            } else {
                sanitize_terminal(&report.text, TerminalText::Multiline).into_owned()
            };
            DirectCompletion {
                exit_code: ExitCode::Ok,
                stdout,
                stderr,
            }
        }
        Err(error) => failure(error, request.json),
    }
}

fn failure(error: BriefError, json: bool) -> DirectCompletion {
    let (code, exit_code) = match &error {
        BriefError::InvalidBudget => ("invalid_budget", ExitCode::Usage),
        BriefError::InvalidSlug => ("invalid_slug", ExitCode::Usage),
        BriefError::NotFound { .. } => ("page_not_found", ExitCode::Empty),
        BriefError::Capture(_) => ("capture_failed", ExitCode::Operational),
        BriefError::InvalidPage(_) => ("invalid_page", ExitCode::Operational),
    };
    if json {
        DirectCompletion {
            exit_code,
            stdout: crate::args::compact_json_line(
                &serde_json::json!({"ok": false, "code": code, "message": error.to_string()}),
            ),
            stderr: String::new(),
        }
    } else {
        DirectCompletion {
            exit_code,
            stdout: String::new(),
            stderr: format!(
                "{}\n",
                sanitize_terminal(&error.to_string(), TerminalText::Inline)
            ),
        }
    }
}
