use std::fs;

use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::Value;
use yams_cli::{DirectOperation, ParseOutcome, parse_direct_request};

const PAGE: &str = "---\nslug: alpha\ntitle: Alpha beacon\ntype: gotcha\nstatus: current\nowner: shared\nupdated: 2026-08-08\nverified: 2026-08-08\nsummary: A fictional beacon requires violet mode.\n---\n\nEnable violet mode before starting the beacon.\n";

#[test]
fn brief_is_explicit_and_escaped_or_embedded_search_words_stay_queries() {
    let ParseOutcome::Request(request) =
        parse_direct_request(["yams", "brief", "alpha", "--max-bytes", "512", "--json"])
    else {
        panic!("expected brief request");
    };
    assert_eq!(request.operation, DirectOperation::Brief);
    let options = request.brief.unwrap();
    assert_eq!(options.max_bytes, 512);
    assert_eq!(options.slugs, ["alpha"]);
    for args in [
        vec!["yams", "--", "brief"],
        vec!["yams", "a brief explanation"],
        vec!["yams", "a", "brief", "explanation"],
    ] {
        let ParseOutcome::Request(request) = parse_direct_request(args) else {
            panic!("expected search request");
        };
        assert_eq!(request.operation, DirectOperation::Search);
    }
}

#[test]
fn brief_rejects_search_flags_bad_slugs_and_invalid_budgets_before_io() {
    for args in [
        vec!["brief", "--max-bytes", "255"],
        vec!["brief", "--max-bytes", "65537"],
        vec!["brief", "--index"],
        vec!["brief", "--all"],
        vec!["brief", "--no-gate"],
        vec!["brief", "../escape"],
        vec!["brief", "--max-bytes", "garbage"],
    ] {
        cargo_bin_cmd!("yams").args(args).assert().code(2);
    }
    cargo_bin_cmd!("yams")
        .args(["brief", "--help"])
        .assert()
        .success();
}

#[test]
fn brief_binary_needs_no_model_store_or_service_and_bounds_text() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    let wiki = project.join(".agents/memory");
    fs::create_dir_all(wiki.join("pages")).unwrap();
    fs::write(wiki.join("pages/alpha.md"), PAGE).unwrap();
    fs::write(wiki.join("INDEX.md"), "Old catalog.\n").unwrap();
    let state = tmp.path().join("unused-state");
    // A configured socket containing invalid data must never be contacted.
    let socket = tmp.path().join("not-a-socket");
    fs::write(&socket, "not a service").unwrap();
    let output = cargo_bin_cmd!("yams")
        .args(["brief", "--json", "--max-bytes", "512", "--project"])
        .arg(&project)
        .env("YAMS_HOME", &state)
        .env("YAMS_SERVICE_SOCKET", &socket)
        .assert()
        .success()
        .get_output()
        .clone();
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["brief"]["included_pages"], 1);
    let text = result["brief"]["text"].as_str().unwrap();
    assert!(text.contains("pages/alpha.md"));
    assert!(text.contains("Enable violet mode"));
    assert!(text.len() <= 512);
    assert_eq!(result["brief"]["used_bytes"], text.len());
    assert!(output.stderr.is_empty());
    assert!(!state.exists());
    assert_eq!(
        fs::read_to_string(wiki.join("pages/alpha.md")).unwrap(),
        PAGE
    );
    assert_eq!(
        fs::read_to_string(wiki.join("INDEX.md")).unwrap(),
        "Old catalog.\n"
    );
    let missing = cargo_bin_cmd!("yams")
        .args(["brief", "missing", "--json", "--project"])
        .arg(&project)
        .env("YAMS_HOME", &state)
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    let result: Value = serde_json::from_slice(&missing).unwrap();
    assert_eq!(result["code"], "page_not_found");
}

#[test]
fn brief_missing_wiki_returns_an_explicit_json_error_without_creating_it() {
    let tmp = tempfile::tempdir().unwrap();
    let output = cargo_bin_cmd!("yams")
        .args(["brief", "--json", "--project"])
        .arg(tmp.path())
        .env("YAMS_HOME", tmp.path().join("state"))
        .assert()
        .code(4)
        .get_output()
        .stdout
        .clone();
    let result: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(result["code"], "capture_failed");
    assert!(!tmp.path().join(".agents").exists());
}

#[test]
fn brief_ignores_runtime_layout_env_and_empty_yams_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    let wiki = project.join(".agents/memory");
    fs::create_dir_all(wiki.join("pages")).unwrap();
    fs::write(wiki.join("pages/alpha.md"), PAGE).unwrap();
    fs::write(wiki.join("INDEX.md"), "Old catalog.\n").unwrap();

    let output = cargo_bin_cmd!("yams")
        .args(["brief", "--json", "--project"])
        .arg(&project)
        .env_remove("HOME")
        .env_remove("YAMS_HOME")
        .env("TMPDIR", "relative/tmp")
        .env("YAMS_DIRS", "")
        .assert()
        .success()
        .get_output()
        .clone();
    assert!(
        output.stderr.is_empty(),
        "unexpected stderr: {:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["brief"]["included_pages"], 1);
}
