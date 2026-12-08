use std::fs;
use std::os::unix::fs::symlink;

use chrono::NaiveDate;
use tempfile::{TempDir, tempdir};
use yams_wiki::{
    BriefError, BriefOptions, HealthError, HealthKind, HealthOptions, brief_snapshot, brief_wiki,
    capture_wiki, health_snapshot, health_wiki,
};

fn page(slug: &str, title: &str, body: &str) -> String {
    format!(
        "---\nslug: {slug}\ntitle: {title}\ntype: decision\nstatus: current\nowner: shared\nupdated: 2026-01-01\nverified: 2026-01-01\nsummary: A fictional {slug} summary.\n---\n\n{body}\n"
    )
}

fn wiki(pages: &[(&str, String)]) -> TempDir {
    let tmp = tempdir().unwrap();
    fs::create_dir(tmp.path().join("pages")).unwrap();
    fs::write(
        tmp.path().join("INDEX.md"),
        "A deliberately stale catalog.\n",
    )
    .unwrap();
    for (slug, source) in pages {
        fs::write(tmp.path().join("pages").join(format!("{slug}.md")), source).unwrap();
    }
    tmp
}

fn health_options() -> HealthOptions {
    HealthOptions {
        as_of: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        stale_days: 180,
    }
}

#[test]
fn brief_covers_later_pages_before_spending_budget_on_the_first_body() {
    let large = "A fictional long explanation. ".repeat(500);
    let tmp = wiki(&[
        ("alpha", page("alpha", "Alpha", &large)),
        ("beta", page("beta", "Beta", "A complete small fact.")),
    ]);
    let report = brief_wiki(
        tmp.path(),
        &BriefOptions {
            max_bytes: 650,
            ..BriefOptions::default()
        },
    )
    .unwrap();
    assert_eq!(report.included_pages, 2);
    assert!(report.text.contains("A fictional alpha summary."));
    assert!(report.text.contains("A complete small fact."));
    assert!(!report.text.contains(&large));
    assert_eq!(report.used_bytes, report.text.len());
    assert!(report.used_bytes <= 650);
    assert!(report.isolated);
}

#[test]
fn brief_budget_includes_unicode_metadata_and_footer_at_every_small_bound() {
    let tmp = wiki(&[
        ("alpha", page("alpha", "月の観測 🌙", &"月 🌙 ".repeat(80))),
        ("beta", page("beta", "Beta", "A whole sentence.")),
    ]);
    let snapshot = capture_wiki(tmp.path()).unwrap();
    for max_bytes in 256..=1200 {
        let report = brief_snapshot(
            &snapshot,
            &BriefOptions {
                max_bytes,
                ..BriefOptions::default()
            },
        )
        .unwrap();
        assert!(report.text.len() <= max_bytes, "budget {max_bytes}");
        assert!(
            report
                .text
                .ends_with("Read sources under .agents/memory/.\n")
        );
        assert_eq!(report.included_pages + report.omitted_pages, 2);
        if report.text.contains("月 🌙") {
            assert!(report.text.contains(&"月 🌙 ".repeat(80).trim().to_owned()));
        }
    }
}

#[test]
fn brief_preserves_priority_order_and_normalizes_crlf_bodies() {
    let long_title = "Priority ".repeat(10);
    let tmp = wiki(&[
        ("first", page("first", &long_title, "First body.")),
        ("second", page("second", "B", "Second body.")),
        (
            "crlf",
            "---\r\nslug: crlf\r\ntitle: Line endings\r\ntype: decision\r\nstatus: current\r\nowner: shared\r\nupdated: 2026-01-01\r\nverified: 2026-01-01\r\nsummary: Normalized body.\r\n---\r\n\r\nLine one.\r\nLine two.\r\n"
                .to_owned(),
        ),
    ]);
    // Tight budget fits only the short-titled second page, not the higher-priority first page:
    // priority order must stop rather than letting `second` jump ahead of `first`.
    let report = brief_wiki(
        tmp.path(),
        &BriefOptions {
            max_bytes: 280,
            slugs: vec!["first".into(), "second".into()],
        },
    )
    .unwrap();
    assert_eq!(report.included_pages, 0);
    assert_eq!(report.omitted_pages, 2);

    let crlf_report = brief_wiki(
        tmp.path(),
        &BriefOptions {
            max_bytes: 4000,
            slugs: vec!["crlf".into()],
        },
    )
    .unwrap();
    assert!(!crlf_report.text.contains('\r'));
    assert!(crlf_report.text.contains("Line one.\nLine two.\n"));
}

#[test]
fn brief_defaults_to_current_project_context_and_explicit_selection_keeps_status() {
    let tmp = wiki(&[
        ("alpha", page("alpha", "Alpha", "Current fact.")),
        (
            "project-context",
            page("project-context", "Project", "Project scope.")
                .replace("type: decision", "type: project-state"),
        ),
        (
            "old",
            page("old", "Old", "Historical evidence.")
                .replace("status: current", "status: historical"),
        ),
        (
            "pending",
            page("pending", "Pending", "Unsettled evidence.")
                .replace("status: current", "status: in-progress"),
        ),
    ]);
    let report = brief_wiki(tmp.path(), &BriefOptions::default()).unwrap();
    assert_eq!(report.selected_pages, 2);
    assert!(
        report.text.find("pages/project-context.md").unwrap()
            < report.text.find("pages/alpha.md").unwrap()
    );
    assert!(!report.text.contains("pages/old.md"));
    let report = brief_wiki(
        tmp.path(),
        &BriefOptions {
            slugs: vec!["old".into(), "pending".into(), "old".into()],
            ..BriefOptions::default()
        },
    )
    .unwrap();
    assert_eq!(report.selected_pages, 2);
    assert!(report.text.contains("[historical; verified"));
    assert!(report.text.contains("[in-progress; verified"));
    assert!(matches!(
        brief_wiki(
            tmp.path(),
            &BriefOptions {
                slugs: vec!["missing".into()],
                ..BriefOptions::default()
            }
        ),
        Err(BriefError::NotFound { .. })
    ));
}

#[test]
fn advisory_duplicates_are_grouped_and_do_not_claim_contradictions() {
    let tmp = wiki(&[
        (
            "alpha",
            page("alpha", "Same title", "    preserve code indentation"),
        ),
        (
            "beta",
            page("beta", "SAME   TITLE", "    preserve code indentation"),
        ),
        (
            "gamma",
            page("gamma", "Third", "A different claim on the same topic."),
        ),
        (
            "old",
            page("old", "Same title", "    preserve code indentation")
                .replace("status: current", "status: historical"),
        ),
    ]);
    let report = health_wiki(
        tmp.path(),
        &HealthOptions {
            stale_days: 365,
            ..health_options()
        },
    )
    .unwrap();
    assert_eq!(report.page_count, 4);
    assert_eq!(report.current_pages, 3);
    assert_eq!(report.findings.len(), 2);
    assert_eq!(report.findings[0].kind, HealthKind::DuplicateTitle);
    assert_eq!(report.findings[1].kind, HealthKind::DuplicateBody);
    for finding in report.findings {
        assert_eq!(finding.paths, ["pages/alpha.md", "pages/beta.md"]);
    }
}

#[test]
fn body_comparison_does_not_collapse_internal_code_indentation() {
    let tmp = wiki(&[
        (
            "alpha",
            page("alpha", "Alpha", "Example:\n\n    call()\n    return"),
        ),
        ("beta", page("beta", "Beta", "Example:\n\ncall()\nreturn")),
    ]);
    let report = health_wiki(
        tmp.path(),
        &HealthOptions {
            stale_days: 365,
            ..health_options()
        },
    )
    .unwrap();
    assert!(report.findings.is_empty());
}

#[test]
fn health_uses_calendar_age_and_reports_bad_dates_without_invalidating_claims() {
    let tmp = wiki(&[
        (
            "due",
            page("due", "Due", "First fact.")
                .replace("verified: 2026-01-01", "verified: 2026-01-02"),
        ),
        (
            "recent",
            page("recent", "Recent", "Second fact.")
                .replace("verified: 2026-01-01", "verified: 2026-01-03"),
        ),
        (
            "future",
            page("future", "Future", "Third fact.")
                .replace("verified: 2026-01-01", "verified: 2026-07-02"),
        ),
        (
            "invalid",
            page("invalid", "Invalid", "Fourth fact.")
                .replace("verified: 2026-01-01", "verified: 2026-02-30"),
        ),
        (
            "unicode",
            page("unicode", "Unicode", "Fifth fact.")
                .replace("verified: 2026-01-01", "verified: ２０２６-０１-０１"),
        ),
    ]);
    let report = health_wiki(tmp.path(), &health_options()).unwrap();
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == HealthKind::VerificationDue && f.paths == ["pages/due.md"])
    );
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.paths == ["pages/recent.md"])
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == HealthKind::FutureVerification)
    );
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|f| f.kind == HealthKind::UninterpretableVerification)
            .count(),
        2
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.message.contains("Age alone does not invalidate"))
    );
}

#[test]
fn views_refuse_incomplete_snapshots_and_preserve_all_source_bytes() {
    let source = page("alpha", "Alpha", "A fictional fact.");
    let tmp = wiki(&[("alpha", source.clone())]);
    brief_wiki(tmp.path(), &BriefOptions::default()).unwrap();
    health_wiki(tmp.path(), &health_options()).unwrap();
    assert_eq!(
        fs::read_to_string(tmp.path().join("pages/alpha.md")).unwrap(),
        source
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("INDEX.md")).unwrap(),
        "A deliberately stale catalog.\n"
    );
    symlink(
        tmp.path().join("pages/alpha.md"),
        tmp.path().join("pages/unsafe.md"),
    )
    .unwrap();
    assert!(matches!(
        brief_wiki(tmp.path(), &BriefOptions::default()),
        Err(BriefError::InvalidPage(_))
    ));
    assert!(matches!(
        health_wiki(tmp.path(), &health_options()),
        Err(HealthError::InvalidPage(_))
    ));
    fs::remove_file(tmp.path().join("pages/unsafe.md")).unwrap();
    fs::write(tmp.path().join("pages/invalid.md"), "not a canonical page").unwrap();
    let snapshot = capture_wiki(tmp.path()).unwrap();
    assert!(matches!(
        brief_snapshot(&snapshot, &BriefOptions::default()),
        Err(BriefError::InvalidPage(_))
    ));
    assert!(matches!(
        health_snapshot(&snapshot, &health_options()),
        Err(HealthError::InvalidPage(_))
    ));
}

#[test]
fn invalid_options_and_missing_wikis_do_not_create_directories() {
    let tmp = tempdir().unwrap();
    let absent = tmp.path().join("absent");
    assert!(matches!(
        brief_wiki(
            &absent,
            &BriefOptions {
                max_bytes: 0,
                ..BriefOptions::default()
            }
        ),
        Err(BriefError::InvalidBudget)
    ));
    assert!(matches!(
        brief_wiki(
            &absent,
            &BriefOptions {
                slugs: vec!["../escape".into()],
                ..BriefOptions::default()
            }
        ),
        Err(BriefError::InvalidSlug)
    ));
    assert!(matches!(
        health_wiki(
            &absent,
            &HealthOptions {
                stale_days: 0,
                ..health_options()
            }
        ),
        Err(HealthError::InvalidThreshold)
    ));
    assert!(matches!(
        brief_wiki(&absent, &BriefOptions::default()),
        Err(BriefError::Capture(_))
    ));
    assert!(matches!(
        health_wiki(&absent, &health_options()),
        Err(HealthError::Capture(_))
    ));
    assert!(!absent.exists());
}

#[test]
fn brief_packs_bodies_by_body_length_not_heading_plus_body_length() {
    let long_title = "A considerably long winding title ".repeat(8);
    let short_body = "Short body.";
    let longer_body = "A somewhat longer body of text that does not fit nearly as easily.";
    let tmp = wiki(&[
        ("alpha", page("alpha", long_title.trim(), short_body)),
        ("beta", page("beta", "B", longer_body)),
    ]);
    let snapshot = capture_wiki(tmp.path()).unwrap();
    let mut saw_short_without_long = false;
    for max_bytes in 256..=4000 {
        let report = brief_snapshot(
            &snapshot,
            &BriefOptions {
                max_bytes,
                ..BriefOptions::default()
            },
        )
        .unwrap();
        let has_short = report.text.contains(short_body);
        let has_long = report.text.contains(longer_body);
        assert!(
            !(has_long && !has_short),
            "budget {max_bytes}: the longer body packed before the shorter body"
        );
        saw_short_without_long |= has_short && !has_long;
    }
    assert!(
        saw_short_without_long,
        "some budget must fit the short body without the longer body"
    );
}
