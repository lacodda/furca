//! The `furca` binary end to end, on repositories built by `git` in a temp
//! directory.

use std::path::Path;
use std::process::{Command, Output};

fn git(dir: &Path, args: &[&str]) {
    let empty = dir.join(".no-config");
    std::fs::write(&empty, "").expect("empty config");
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", &empty)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Ada Author")
        .env("GIT_AUTHOR_EMAIL", "ada@example.com")
        .env("GIT_COMMITTER_NAME", "Ada Author")
        .env("GIT_COMMITTER_EMAIL", "ada@example.com")
        .env("GIT_AUTHOR_DATE", "1700000000 +0000")
        .env("GIT_COMMITTER_DATE", "1700000000 +0000")
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed");
}

fn repo_with(commits: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    git(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
    // The empty configuration `git` above leaves is no file of the repository.
    std::fs::write(
        dir.path().join(".git/info/exclude"),
        ".no-config
",
    )
    .expect("exclude");
    for message in commits {
        git(
            dir.path(),
            &["commit", "--quiet", "--allow-empty", "-m", message],
        );
    }
    dir
}

fn furca(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_furca"))
        .args(args)
        .arg("-C")
        .arg(dir)
        .output()
        .expect("furca runs")
}

fn stdout(output: &Output) -> String {
    assert!(
        output.status.success(),
        "furca failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).expect("utf-8")
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_str(&stdout(output)).expect("valid JSON")
}

#[test]
fn status_speaks_to_a_person_and_to_a_program() {
    let dir = repo_with(&["first"]);

    let text = stdout(&furca(dir.path(), &["status"]));
    assert!(text.starts_with("On main at "), "{text}");

    let value = json(&furca(dir.path(), &["status", "--json"]));
    assert_eq!(value["branch"], "main");
    assert_eq!(value["detached"], false);
    assert!(value["commit"].as_str().is_some_and(|id| id.len() == 40));
    assert!(value["upstream"].is_null());
    assert_eq!(value["staged"].as_array().map(Vec::len), Some(0));
}

#[test]
fn status_lists_the_working_copy_with_what_each_file_holds() {
    let dir = repo_with(&[]);
    let path = dir.path();
    std::fs::write(path.join(".gitignore"), "*.log\n").expect("write");
    std::fs::write(path.join("a.txt"), "one\ntwo\n").expect("write");
    std::fs::write(path.join("b.txt"), "bee\n").expect("write");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "first"]);

    std::fs::write(path.join("a.txt"), "one\nTWO\n").expect("write");
    git(path, &["add", "a.txt"]);
    std::fs::write(path.join("b.txt"), "bee\nand more\n").expect("write");
    std::fs::write(path.join("logo.png"), b"\x89PNG\0").expect("write");
    std::fs::write(path.join("run.log"), "ignored\n").expect("write");

    let text = stdout(&furca(path, &["status"]));
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("On main at "), "{text}");
    assert_eq!(
        lines[1..],
        [
            "",
            "Staged:",
            "  M a.txt  +1 -1",
            "",
            "Not staged:",
            "  M b.txt  +1 -0",
            "",
            "Untracked:",
            "  A logo.png  binary, 5 B",
        ],
        "{text}"
    );

    let value = json(&furca(path, &["status", "--json"]));
    assert_eq!(value["staged"][0]["path"], "a.txt");
    assert_eq!(value["staged"][0]["lines"]["added"], 1);
    assert_eq!(value["unstaged"][0]["path"], "b.txt");
    assert!(
        value["unstaged"][0]["after"]["id"].is_null(),
        "only on disk"
    );
    assert_eq!(value["untracked"][0]["after"]["content"]["kind"], "binary");
    assert_eq!(value["untracked"][0]["after"]["size"], 5);
    assert_eq!(value["untracked"].as_array().map(Vec::len), Some(1));
}

#[test]
fn diff_shows_either_side_of_the_index() {
    let dir = repo_with(&[]);
    let path = dir.path();
    std::fs::write(path.join("a.txt"), "one\n").expect("write");
    git(path, &["add", "."]);
    git(path, &["commit", "--quiet", "-m", "first"]);
    std::fs::write(path.join("a.txt"), "staged\n").expect("write");
    git(path, &["add", "a.txt"]);
    std::fs::write(path.join("a.txt"), "on disk\n").expect("write");
    std::fs::write(path.join("new.txt"), "brand new\n").expect("write");

    let staged = stdout(&furca(path, &["diff", "--staged"]));
    assert!(staged.contains("-one\n+staged"), "{staged}");
    assert!(!staged.contains("new.txt"), "{staged}");

    let unstaged = stdout(&furca(path, &["diff", "--unstaged"]));
    assert!(unstaged.contains("-staged\n+on disk"), "{unstaged}");
    assert!(
        unstaged.contains("--- /dev/null\n+++ b/new.txt"),
        "{unstaged}"
    );

    let output = furca(path, &["diff", "--staged", "--", "new.txt"]);
    assert_eq!(output.status.code(), Some(2));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("the index did not change new.txt"), "{said}");

    // A commit, or a side of the index: asking for both is a mistake.
    let output = furca(path, &["diff", "HEAD", "--staged"]);
    assert!(!output.status.success());
}

#[test]
fn an_empty_repository_is_a_state_not_a_failure() {
    let dir = repo_with(&[]);

    assert_eq!(
        stdout(&furca(dir.path(), &["status"])).trim(),
        "On main, no commits yet"
    );
    assert_eq!(
        stdout(&furca(dir.path(), &["log"])).trim(),
        "No commits yet"
    );
    assert_eq!(stdout(&furca(dir.path(), &["refs"])).trim(), "No refs yet");

    let log = json(&furca(dir.path(), &["log", "--json"]));
    assert_eq!(log["commits"].as_array().map(Vec::len), Some(0));
    assert_eq!(log["truncated"], false);
}

#[test]
fn log_honours_the_limit_and_says_when_it_cut() {
    let dir = repo_with(&["one", "two", "three"]);

    let text = stdout(&furca(dir.path(), &["log", "-n", "2"]));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].ends_with("  three"), "{text}");
    assert!(lines[0].contains(" 2023-11-14 Ada Author "), "{text}");
    assert!(lines[2].starts_with("... more history"), "{text}");

    let value = json(&furca(dir.path(), &["log", "--limit", "2", "--json"]));
    assert_eq!(value["commits"].as_array().map(Vec::len), Some(2));
    assert_eq!(value["truncated"], true);
    assert_eq!(value["commits"][0]["subject"], "three");
    assert_eq!(
        value["commits"][0]["parents"][0], value["commits"][1]["id"],
        "the second commit is the first one's parent"
    );
}

#[test]
fn refs_marks_the_current_branch() {
    let dir = repo_with(&["first"]);
    git(dir.path(), &["branch", "other"]);
    git(dir.path(), &["tag", "v1"]);

    let text = stdout(&furca(dir.path(), &["refs"]));
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines[0].starts_with("* ") && lines[0].ends_with(" main"),
        "{text}"
    );
    assert!(
        lines[1].starts_with("  ") && lines[1].ends_with(" other"),
        "{text}"
    );
    assert!(lines[2].ends_with(" tag: v1"), "{text}");

    let value = json(&furca(dir.path(), &["refs", "--json"]));
    assert_eq!(
        value["branches"][0]["name"], "main",
        "branches sort by name"
    );
    assert_eq!(value["branches"][0]["head"], true);
    assert_eq!(value["branches"][1]["name"], "other");
    assert_eq!(value["branches"][1]["head"], false);
    assert_eq!(value["tags"][0]["annotated"], false);
}

#[test]
fn refs_say_how_far_a_branch_is_from_its_upstream() {
    let dir = repo_with(&["first", "second"]);
    git(
        dir.path(),
        &["remote", "add", "origin", "https://example.com/r.git"],
    );
    git(
        dir.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD~1"],
    );
    git(dir.path(), &["config", "branch.main.remote", "origin"]);
    git(
        dir.path(),
        &["config", "branch.main.merge", "refs/heads/main"],
    );

    let text = stdout(&furca(dir.path(), &["refs"]));
    assert!(
        text.lines()
            .next()
            .unwrap_or_default()
            .ends_with(" main -> origin/main (1 ahead)"),
        "{text}"
    );

    let value = json(&furca(dir.path(), &["refs", "--json"]));
    let upstream = &value["branches"][0]["upstream"];
    assert_eq!(upstream["name"], "origin/main");
    assert_eq!(upstream["ahead"], 1);
    assert_eq!(upstream["behind"], 0);
}

#[test]
fn outside_a_repository_it_fails_with_a_message_and_a_nonzero_exit() {
    let dir = tempfile::tempdir().expect("temp dir");
    let output = furca(&dir.path().join("missing"), &["status"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("furca: could not open the repository"),
        "{stderr}"
    );
    assert!(output.stdout.is_empty(), "nothing half-printed on stdout");
}

#[test]
fn an_error_exits_two_so_a_script_can_tell_it_from_a_no() {
    let dir = tempfile::tempdir().expect("temp dir");
    let output = furca(&dir.path().join("missing"), &["status"]);
    assert_eq!(output.status.code(), Some(2));
}

/// A project with a `release.toml`, released at v0.1.0 a moment ago and with
/// one feature since. Dated now, so its dependency update is fresh.
fn released_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    let write = |path: &str, text: &str| {
        let full = dir.path().join(path);
        std::fs::create_dir_all(full.parent().expect("a parent")).expect("dirs");
        std::fs::write(full, text).expect("write");
    };
    write(
        "Cargo.toml",
        "[package]\nname = \"plan-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\ndescription = \"A fixture.\"\nreadme = \"README.md\"\n",
    );
    write("README.md", "# plan-fixture\n\nPin it with `v0.1.0`.\n");
    write("CHANGELOG.md", "# Changelog\n\n## [0.1.0] - 2026-01-01\n");
    write(".github/workflows/ci.yml", "name: CI\n");
    write(
        "release.toml",
        "[project]\nname = \"plan-fixture\"\nchangelog = \"CHANGELOG.md\"\nmanifests = [\"Cargo.toml\"]\n\n[gate]\ncommands = [\"cargo test\"]\n\n[ci]\nprovider = \"github\"\nworkflow = \"ci.yml\"\n",
    );
    let now = format!(
        "{} +0000",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_secs()
    );
    let git_now = |args: &[&str]| {
        let empty = dir.path().join(".no-config");
        std::fs::write(&empty, "").expect("empty config");
        let status = Command::new("git")
            .args(args)
            .current_dir(dir.path())
            .env("GIT_CONFIG_GLOBAL", &empty)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Ada Author")
            .env("GIT_AUTHOR_EMAIL", "ada@example.com")
            .env("GIT_COMMITTER_NAME", "Ada Author")
            .env("GIT_COMMITTER_EMAIL", "ada@example.com")
            .env("GIT_AUTHOR_DATE", &now)
            .env("GIT_COMMITTER_DATE", &now)
            .status()
            .expect("git runs");
        assert!(status.success(), "git {args:?} failed");
    };
    git_now(&["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(dir.path().join(".gitignore"), ".no-config\n").expect("ignore");
    git_now(&["add", "--all"]);
    git_now(&["commit", "--quiet", "-m", "chore(deps): pin the toolchain"]);
    git_now(&["tag", "v0.1.0"]);
    git_now(&[
        "commit",
        "--quiet",
        "--allow-empty",
        "-m",
        "feat: a command",
    ]);
    dir
}

#[test]
fn release_plan_proposes_the_next_number_and_exits_zero_when_ready() {
    let dir = released_project();

    let value = json(&furca(dir.path(), &["release", "plan", "--json"]));
    assert_eq!(value["ready"], true, "{value:#}");
    assert_eq!(value["released"], "0.1.0");
    assert_eq!(value["proposed"]["version"], "0.2.0");
    assert_eq!(value["steps"]["tag"], "v0.2.0");

    let output = furca(dir.path(), &["release", "plan"]);
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout).expect("utf-8");
    assert!(
        text.starts_with("plan-fixture 0.1.0 -> 0.2.0, a minor step"),
        "{text}"
    );
    assert!(
        text.contains("README.md line 3: v0.1.0 -> v0.2.0"),
        "{text}"
    );
    assert!(
        text.trim_end()
            .ends_with("Ready: nothing stands in the way."),
        "{text}"
    );
}

#[test]
fn release_plan_exits_one_when_something_stands_in_the_way() {
    let dir = released_project();
    std::fs::write(
        dir.path().join("README.md"),
        "# plan-fixture\n\nPin it with `v0.0.9`.\n",
    )
    .expect("write");

    let output = furca(dir.path(), &["release", "plan"]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stdout).expect("utf-8");
    assert!(text.contains("README.md:3: v0.0.9"), "{text}");
    assert!(
        text.trim_end().ends_with("Not ready: texts fails."),
        "{text}"
    );
}

#[test]
fn release_plan_without_release_toml_says_so_and_exits_two() {
    let dir = repo_with(&["first"]);
    let output = furca(dir.path(), &["release", "plan"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("furca: no release.toml in "), "{stderr}");
}

#[test]
fn release_resume_with_nothing_under_way_says_so_and_exits_one() {
    let dir = released_project();
    let output = furca(dir.path(), &["release", "resume"]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stdout).expect("utf-8");
    assert!(text.contains("no release is under way here"), "{text}");

    let output = furca(dir.path(), &["release", "resume", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("one JSON document");
    assert_eq!(value["released"], false);
    assert_eq!(value["steps"][0]["name"], "plan");
    assert_eq!(value["steps"][0]["status"], "stopped");
    assert_eq!(value["steps"][9]["status"], "ahead");
}

#[test]
fn release_run_without_a_remote_stops_before_touching_anything() {
    let dir = released_project();
    let output = furca(dir.path(), &["release", "run"]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stdout).expect("utf-8");
    assert!(text.contains("nowhere to go"), "{text}");
    let manifest = std::fs::read_to_string(dir.path().join("Cargo.toml")).expect("read");
    assert!(manifest.contains("version = \"0.1.0\""), "{manifest}");
}

#[test]
fn push_without_a_remote_says_to_add_one_and_exits_two() {
    let dir = repo_with(&["first"]);
    let output = furca(dir.path(), &["push"]);
    assert_eq!(output.status.code(), Some(2));
    let error = String::from_utf8(output.stderr).expect("utf-8");
    assert!(error.contains("no remote to push to"), "{error}");
}

/// The id `rev` names in the repository at `dir`.
fn rev(dir: &Path, rev: &str) -> String {
    let output = Command::new("git")
        .args(["rev-parse", rev])
        .current_dir(dir)
        .output()
        .expect("git runs");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn bare_repo() -> tempfile::TempDir {
    let bare = tempfile::tempdir().expect("temp dir");
    git(
        bare.path(),
        &["init", "--quiet", "--bare", "--initial-branch=main"],
    );
    bare
}

#[test]
fn remotes_are_added_fetched_pushed_to_together_renamed_pruned_and_removed() {
    let dir = repo_with(&["first"]);
    let (origin, mirror) = (bare_repo(), bare_repo());
    let origin_url = origin.path().to_str().expect("utf-8");
    let mirror_url = mirror.path().to_str().expect("utf-8");

    let added = json(&furca(
        dir.path(),
        &["remote", "add", "origin", origin_url, "--json"],
    ));
    assert_eq!(added[0]["name"], "origin");
    let added = json(&furca(
        dir.path(),
        &["remote", "add", "mirror", mirror_url, "--json"],
    ));
    let names: Vec<&str> = added
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|r| r["name"].as_str())
        .collect();
    assert_eq!(names, ["mirror", "origin"]);

    // A branch that follows nothing goes to `origin` and follows it after.
    let pushed = json(&furca(dir.path(), &["push", "--all-remotes", "--json"]));
    assert_eq!(pushed["branch"], "main");
    assert_eq!(pushed["pushed"].as_array().map(Vec::len), Some(2));
    assert_eq!(pushed["failed"].as_array().map(Vec::len), Some(0));
    let followed: Vec<&str> = pushed["pushed"]
        .as_array()
        .expect("a list")
        .iter()
        .filter(|p| p["upstream_set"] == true)
        .filter_map(|p| p["remote"].as_str())
        .collect();
    assert_eq!(followed, ["origin"]);
    let head = rev(dir.path(), "HEAD");
    assert_eq!(rev(origin.path(), "main"), head);
    assert_eq!(rev(mirror.path(), "main"), head);

    git(mirror.path(), &["branch", "gone", "main"]);
    let fetched = json(&furca(dir.path(), &["fetch", "--all", "--json"]));
    assert_eq!(fetched["remotes"], serde_json::json!(["mirror", "origin"]));
    assert_eq!(fetched["moved"][0]["name"], "refs/remotes/mirror/gone");
    git(mirror.path(), &["branch", "--delete", "--force", "gone"]);
    let pruned = stdout(&furca(dir.path(), &["remote", "prune", "mirror"]));
    assert!(pruned.contains("mirror/gone  gone"), "{pruned}");

    let renamed = stdout(&furca(
        dir.path(),
        &["remote", "rename", "mirror", "backup"],
    ));
    assert!(
        renamed.starts_with("Renamed mirror to backup."),
        "{renamed}"
    );
    let removed = json(&furca(
        dir.path(),
        &["remote", "remove", "backup", "--json"],
    ));
    assert_eq!(removed.as_array().map(Vec::len), Some(1));
    assert_eq!(stdout(&furca(dir.path(), &["remote"])).lines().count(), 1);
}

#[test]
fn pull_brings_what_another_clone_pushed() {
    let dir = repo_with(&["first"]);
    let origin = bare_repo();
    let url = origin.path().to_str().expect("utf-8");
    git(dir.path(), &["remote", "add", "origin", url]);
    git(
        dir.path(),
        &["push", "--quiet", "--set-upstream", "origin", "main"],
    );
    let parent = tempfile::tempdir().expect("temp dir");
    git(parent.path(), &["clone", "--quiet", url, "other"]);
    let other = parent.path().join("other");
    git(
        &other,
        &["commit", "--quiet", "--allow-empty", "-m", "theirs"],
    );
    git(&other, &["push", "--quiet", "origin", "main"]);

    let pulled = json(&furca(dir.path(), &["pull", "--ff-only", "--json"]));
    assert_eq!(pulled["upstream"], "origin/main");
    assert_eq!(pulled["to"], rev(&other, "HEAD"));
    let again = stdout(&furca(dir.path(), &["pull"]));
    assert_eq!(again.trim(), "main is up to date with origin/main");
}

#[test]
fn push_sends_the_branch_and_checks_refuse_a_remote_that_is_no_forge() {
    let dir = repo_with(&["first"]);
    let bare = tempfile::tempdir().expect("temp dir");
    git(
        bare.path(),
        &["init", "--quiet", "--bare", "--initial-branch=main"],
    );
    let url = bare.path().to_str().expect("utf-8");
    git(dir.path(), &["remote", "add", "origin", url]);
    git(
        dir.path(),
        &["push", "--quiet", "--set-upstream", "origin", "main"],
    );
    git(
        dir.path(),
        &["commit", "--quiet", "--allow-empty", "-m", "second"],
    );

    let value = json(&furca(dir.path(), &["push", "--json"]));
    assert_eq!(value["pushed"][0]["remote"], "origin");
    assert_eq!(value["pushed"][0]["to"], "refs/heads/main");
    assert_eq!(value["branch"], "main");
    assert!(value["ci"].is_null());
    let head = value["pushed"][0]["commit"]
        .as_str()
        .expect("an id")
        .to_owned();
    let remote = Command::new("git")
        .args(["rev-parse", "main"])
        .current_dir(bare.path())
        .output()
        .expect("git runs");
    assert_eq!(String::from_utf8_lossy(&remote.stdout).trim(), head);

    for args in [&["checks"][..], &["push", "--wait-ci"][..]] {
        let output = furca(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let error = String::from_utf8(output.stderr).expect("utf-8");
        assert!(
            error.contains("is not a repository on GitHub or Forgejo"),
            "{error}"
        );
    }
}

/// A workflow's step reads the answer from its outputs, and a commit that is no
/// release does not fail it.
#[test]
fn release_due_answers_the_workflow_it_runs_in() {
    let dir = released_project();
    let origin = dir.path().join("origin.git");
    let origin = origin.to_str().expect("utf-8");
    git(
        dir.path(),
        &["init", "--quiet", "--bare", "-b", "main", origin],
    );
    git(dir.path(), &["remote", "add", "origin", origin]);
    git(dir.path(), &["push", "--quiet", "origin", "main", "v0.1.0"]);
    let due = |event: &str| {
        let outputs = dir.path().join(format!("{event}.outputs"));
        let output = Command::new(env!("CARGO_BIN_EXE_furca"))
            .args(["release", "due", "-C"])
            .arg(dir.path())
            .env("GITHUB_EVENT_NAME", event)
            .env("GITHUB_REF_NAME", "main")
            .env("GITHUB_OUTPUT", &outputs)
            .output()
            .expect("furca runs");
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        (
            String::from_utf8(output.stdout).expect("utf-8"),
            std::fs::read_to_string(&outputs).expect("the outputs"),
        )
    };
    let (said, outputs) = due("push");
    assert_eq!(
        said.trim(),
        "plan-fixture nothing to put out: v0.1.0 is out"
    );
    assert_eq!(
        outputs,
        "due=false\nversion=0.1.0\ntag=v0.1.0\nearly=false\n"
    );

    let manifest = std::fs::read_to_string(dir.path().join("Cargo.toml")).expect("a manifest");
    std::fs::write(
        dir.path().join("Cargo.toml"),
        manifest.replace("0.1.0", "0.2.0"),
    )
    .expect("write");
    git(dir.path(), &["add", "Cargo.toml"]);
    git(
        dir.path(),
        &["commit", "--quiet", "-m", "chore(release): v0.2.0"],
    );
    let (said, outputs) = due("push");
    assert_eq!(said.trim(), "plan-fixture v0.2.0 goes out from this commit");
    let expected = "due=true\nversion=0.2.0\ntag=v0.2.0\nearly=false\n";
    assert!(outputs.ends_with(expected), "{outputs}");
    let (said, _) = due("schedule");
    assert_eq!(
        said.trim(),
        "plan-fixture nothing to put out: a schedule puts nothing out"
    );
}

#[test]
fn release_verify_needs_a_forge_and_says_why_it_has_none() {
    let dir = released_project();
    let output = furca(dir.path(), &["release", "verify"]);
    assert_eq!(output.status.code(), Some(2));
    let error = String::from_utf8(output.stderr).expect("utf-8");
    assert!(error.contains("no forge to ask"), "{error}");

    let bare = tempfile::tempdir().expect("temp dir");
    git(
        bare.path(),
        &["init", "--quiet", "--bare", "--initial-branch=main"],
    );
    git(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            bare.path().to_str().expect("utf-8"),
        ],
    );
    let output = furca(dir.path(), &["release", "verify", "v0.1.0", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let error = String::from_utf8(output.stderr).expect("utf-8");
    assert!(
        error.contains("is not a repository on GitHub or Forgejo"),
        "{error}"
    );
    assert!(output.stdout.is_empty(), "no half of a document");
}

/// Runs `furca line` with `args` and nothing else: it takes no `-C`.
fn furca_line(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_furca"))
        .arg("line")
        .args(args)
        .output()
        .expect("furca runs")
}

/// A repository named `name` in `parent` with one commit tagged `v0.1.0`
/// and `origin/main` on it, as if pushed: settled until a test unsettles it.
fn settled_repo(parent: &Path, name: &str) -> std::path::PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).expect("dir");
    git(&dir, &["init", "--quiet", "--initial-branch=main"]);
    // The helper's own config file is the repository's business, not a change.
    std::fs::write(
        dir.join(".git").join("info").join("exclude"),
        ".no-config\n",
    )
    .expect("exclude");
    git(&dir, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
    git(&dir, &["tag", "v0.1.0"]);
    git(
        &dir,
        &["remote", "add", "origin", "https://example.com/app.git"],
    );
    git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&dir, &["config", "branch.main.remote", "origin"]);
    git(&dir, &["config", "branch.main.merge", "refs/heads/main"]);
    dir
}

#[test]
fn line_reads_every_repository_a_pattern_matches_into_one_table() {
    let parent = tempfile::tempdir().expect("temp dir");
    settled_repo(parent.path(), "alpha");
    let beta = settled_repo(parent.path(), "beta");
    git(
        &beta,
        &["commit", "--quiet", "--allow-empty", "-m", "second"],
    );
    std::fs::write(beta.join("notes.txt"), "scratch\n").expect("write");
    std::fs::create_dir_all(parent.path().join("not-a-repo")).expect("dir");
    let pattern = parent.path().join("*");
    let pattern = pattern.to_str().expect("utf-8");

    let output = furca_line(&[pattern]);
    assert_eq!(output.status.code(), Some(1), "beta holds work only here");
    let text = String::from_utf8(output.stdout).expect("utf-8");
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("REPOSITORY  BRANCH"), "{text}");
    assert!(
        lines[1].starts_with("alpha ") && lines[1].ends_with("  -"),
        "{text}"
    );
    assert!(lines[1].contains(" up to date "), "{text}");
    assert!(lines[2].starts_with("beta "), "{text}");
    assert!(lines[2].contains(" 1 ahead "), "{text}");
    assert!(lines[2].ends_with("  1 untracked, 1 unpushed"), "{text}");
    assert_eq!(
        lines.len(),
        5,
        "no row for the directory that is not a repository"
    );
    assert_eq!(
        lines[4],
        "2 repositories: 1 settled, 1 with work only here."
    );

    let output = furca_line(&[pattern, "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(value["source"], "paths");
    assert_eq!(value["settled"], false);
    let alpha = &value["repositories"][0];
    assert_eq!(alpha["name"], "alpha");
    assert!(
        alpha["path"]
            .as_str()
            .is_some_and(|p| Path::new(p).is_absolute())
    );
    assert_eq!(alpha["settled"], true);
    assert!(alpha.get("error").is_none());
    let beta = &value["repositories"][1]["standing"];
    assert_eq!(beta["branch"], "main");
    assert_eq!(beta["upstream"]["name"], "origin/main");
    assert_eq!(beta["upstream"]["ahead"], 1);
    assert_eq!(beta["upstream"]["behind"], 0);
    assert_eq!(beta["untracked"], 1);
    assert_eq!(beta["unpushed"], 1);
    assert_eq!(beta["tag"]["name"], "v0.1.0");
    assert_eq!(beta["tag"]["since"], 1);
    assert_eq!(beta["commit"]["subject"], "second");
    assert!(beta["operation"].is_null());
}

#[test]
fn line_exits_zero_when_every_repository_is_settled() {
    let parent = tempfile::tempdir().expect("temp dir");
    let alpha = settled_repo(parent.path(), "alpha");
    std::fs::create_dir_all(alpha.join("src")).expect("dir");
    let inside = alpha.join("src");

    // A path inside a repository names it, and naming it twice reads it once.
    let output = furca_line(&[
        inside.to_str().expect("utf-8"),
        alpha.to_str().expect("utf-8"),
    ]);
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout).expect("utf-8");
    assert!(
        text.trim_end().ends_with("1 repository, all settled."),
        "{text}"
    );
    assert_eq!(text.lines().count(), 4, "{text}");
}

#[test]
fn line_refuses_a_pattern_that_matches_nothing_and_exits_two() {
    let parent = tempfile::tempdir().expect("temp dir");
    let pattern = parent.path().join("*");
    let output = furca_line(&[pattern.to_str().expect("utf-8")]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("matches no repository"), "{stderr}");
    assert!(output.stdout.is_empty());
}

/// `furca` with the repository named right after the command, for commands
/// whose paths come last, after `--`.
fn furca_in(dir: &Path, command: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_furca"))
        .arg(command)
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("furca runs")
}

/// A repository whose second commit changes a text file, adds a binary and
/// renames a file.
fn repo_with_changes() -> tempfile::TempDir {
    let dir = repo_with(&[]);
    let write =
        |path: &str, content: &[u8]| std::fs::write(dir.path().join(path), content).expect("write");
    write("notes.txt", b"one\ntwo\nthree\n");
    write("old.md", b"a\nb\nc\nd\ne\nf\n");
    git(dir.path(), &["add", "notes.txt", "old.md"]);
    git(dir.path(), &["commit", "--quiet", "-m", "first"]);
    write("notes.txt", b"one\n2\nthree\nfour\n");
    write("logo.png", &[0x89, b'P', b'N', b'G', 0, 0, 0, 0, 1, 2]);
    git(dir.path(), &["mv", "old.md", "new.md"]);
    git(dir.path(), &["add", "notes.txt", "logo.png"]);
    git(
        dir.path(),
        &["commit", "--quiet", "-m", "second", "-m", "With a body."],
    );
    dir
}

#[test]
fn show_lists_what_a_commit_changed_with_lines_and_sizes() {
    let dir = repo_with_changes();

    let text = stdout(&furca(dir.path(), &["show"]));
    assert!(text.starts_with("commit "), "{text}");
    assert!(
        text.contains("\n    second\n    \n    With a body.\n"),
        "{text}"
    );
    assert!(text.contains(" A logo.png "), "{text}");
    assert!(text.contains("binary, 10 B"), "{text}");
    assert!(text.contains(" R old.md -> new.md "), "{text}");
    assert!(text.contains(" M notes.txt "), "{text}");
    assert!(text.contains("+2 -1"), "{text}");
    assert!(text.trim_end().ends_with("3 files, +2 -1"), "{text}");

    let value = json(&furca(dir.path(), &["show", "--json"]));
    assert_eq!(value["message"], "second\n\nWith a body.");
    let files = value["changes"]["files"].as_array().expect("files");
    let logo = files
        .iter()
        .find(|f| f["path"] == "logo.png")
        .expect("logo");
    assert_eq!(logo["after"]["content"]["kind"], "binary");
    assert_eq!(logo["after"]["size"], 10);
    assert!(logo["lines"].is_null());
}

#[test]
fn diff_prints_patches_and_refuses_a_path_the_commit_did_not_change() {
    let dir = repo_with_changes();

    let text = stdout(&furca_in(dir.path(), "diff", &["HEAD", "--", "notes.txt"]));
    assert_eq!(
        text.trim_end(),
        "diff notes.txt\n--- a/notes.txt\n+++ b/notes.txt\n@@ -1,3 +1,4 @@\n one\n-two\n+2\n three\n+four"
    );
    let binary = stdout(&furca_in(dir.path(), "diff", &["HEAD", "--", "logo.png"]));
    assert!(binary.contains("logo.png: binary, 10 B"), "{binary}");

    let patches = json(&furca_in(dir.path(), "diff", &["--json", "-U", "0"]));
    let patches = patches.as_array().expect("an array of patches");
    assert_eq!(patches.len(), 3);
    let notes = patches
        .iter()
        .find(|p| p["file"]["path"] == "notes.txt")
        .expect("notes");
    assert_eq!(
        notes["hunks"].as_array().map(Vec::len),
        Some(2),
        "no context joins nothing"
    );

    let missing = furca_in(dir.path(), "diff", &["HEAD", "--", "nothing.txt"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("did not change nothing.txt"));
}

#[test]
fn log_after_a_double_dash_is_the_history_of_one_file_through_a_rename() {
    let dir = repo_with_changes();

    let text = stdout(&furca_in(dir.path(), "log", &["--", "new.md"]));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(
        lines[0].contains(" R ") && lines[0].ends_with("(old.md -> new.md) +0 -0"),
        "{text}"
    );
    assert!(
        lines[1].contains(" A ") && lines[1].ends_with("(old.md) +6 -0"),
        "{text}"
    );

    let value = json(&furca_in(dir.path(), "log", &["--json", "--", "new.md"]));
    assert_eq!(value["commits"][0]["change"]["status"], "renamed");
    assert_eq!(value["commits"][0]["change"]["from"], "old.md");
    assert_eq!(value["commits"][0]["change"]["similarity"], 100);
    assert_eq!(value["commits"][1]["change"]["path"], "old.md");
    assert_eq!(value["commits"][1]["change"]["lines"]["added"], 6);

    // From the commit before the move, the history of the old path.
    let before = stdout(&furca_in(dir.path(), "log", &["HEAD^", "--", "old.md"]));
    assert_eq!(before.lines().count(), 1, "{before}");
    assert!(before.contains(" A "), "{before}");
    // And a revision without a path starts the whole history there.
    let first = stdout(&furca_in(dir.path(), "log", &["HEAD^"]));
    assert_eq!(first.lines().count(), 1, "{first}");
    assert!(first.trim_end().ends_with("first"), "{first}");
}

#[test]
fn blame_names_the_commit_of_each_line_and_reads_the_file_before_a_change() {
    let dir = repo_with_changes();
    let path = dir.path();
    let (first, second) = (rev(path, "HEAD^"), rev(path, "HEAD"));

    let text = stdout(&furca_in(path, "blame", &["--", "notes.txt"]));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            format!("{} 2023-11-14 Ada Author 1  one", &first[..7]),
            format!("{} 2023-11-14 Ada Author 2  2", &second[..7]),
            format!("{} 2023-11-14 Ada Author 3  three", &first[..7]),
            format!("{} 2023-11-14 Ada Author 4  four", &second[..7]),
        ]
    );
    // A file moved since says the path each line had.
    let moved = stdout(&furca_in(path, "blame", &["--", "new.md"]));
    assert!(
        moved.lines().all(|line| line.contains(" old.md ")),
        "{moved}"
    );

    let value = json(&furca_in(path, "blame", &["--json", "--", "notes.txt"]));
    assert_eq!(value["commit"], second.as_str());
    assert_eq!(value["hunks"].as_array().map(Vec::len), Some(4));
    assert_eq!(value["hunks"][1]["commit"], second.as_str());
    assert_eq!(value["hunks"][1]["lines"]["start"], 1);
    assert_eq!(value["hunks"][2]["origin"], 2);
    assert_eq!(value["commits"].as_array().map(Vec::len), Some(2));

    let before = stdout(&furca_in(path, "blame", &["HEAD^", "--", "notes.txt"]));
    assert_eq!(before.lines().count(), 3, "{before}");
    assert!(
        before.lines().all(|line| line.starts_with(&first[..7])),
        "{before}"
    );

    let binary = stdout(&furca_in(path, "blame", &["--", "logo.png"]));
    assert!(binary.contains("logo.png is a binary file"), "{binary}");
    let missing = refusal(&furca_in(path, "blame", &["HEAD^", "--", "logo.png"]));
    assert!(missing.contains("HEAD^ has no file logo.png"), "{missing}");
}

/// What `furca` said on standard error, for a run that refused.
fn refusal(output: &Output) -> String {
    assert_eq!(
        output.status.code(),
        Some(2),
        "furca did not refuse: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn branches_are_made_checked_out_renamed_set_to_follow_and_deleted() {
    let dir = repo_with(&["first"]);
    let path = dir.path();
    let first = rev(path, "HEAD");

    let made = json(&furca(path, &["branch", "create", "topic", "--json"]));
    assert_eq!(made["name"], "topic");
    assert_eq!(made["target"], first.as_str());
    assert_eq!(made["head"], false, "HEAD stays where it is");

    let switched = stdout(&furca(path, &["checkout", "topic"]));
    assert_eq!(
        switched.trim(),
        format!("Checked out topic at {}.", &first[..7])
    );
    git(path, &["commit", "--quiet", "--allow-empty", "-m", "topic"]);
    stdout(&furca(path, &["checkout", "main"]));

    let error = refusal(&furca(path, &["branch", "delete", "topic"]));
    assert!(error.contains("topic holds 1 commit"), "{error}");
    let deleted = json(&furca(
        path,
        &["branch", "delete", "topic", "--force", "--json"],
    ));
    assert_eq!(deleted["lost"], 1);

    let renamed = stdout(&furca(path, &["branch", "rename", "main", "trunk"]));
    assert_eq!(renamed.trim(), "Renamed main to trunk.");
    let listed = stdout(&furca(path, &["branch"]));
    assert_eq!(listed.trim(), format!("* {} trunk", &first[..7]));

    let origin = bare_repo();
    let url = origin.path().to_str().expect("utf-8");
    git(path, &["remote", "add", "origin", url]);
    git(path, &["push", "--quiet", "origin", "trunk:main"]);
    let following = json(&furca(
        path,
        &["branch", "follow", "trunk", "origin/main", "--json"],
    ));
    assert_eq!(following["upstream"]["name"], "origin/main");
    let alone = json(&furca(path, &["branch", "unfollow", "trunk", "--json"]));
    assert!(alone["upstream"].is_null(), "{alone}");
}

#[test]
fn a_branch_is_deleted_here_and_on_its_remotes_in_one_go() {
    let dir = repo_with(&["first"]);
    let path = dir.path();
    let (origin, mirror) = (bare_repo(), bare_repo());
    for (name, bare) in [("origin", &origin), ("mirror", &mirror)] {
        let url = bare.path().to_str().expect("utf-8");
        git(path, &["remote", "add", name, url]);
        git(path, &["push", "--quiet", name, "main"]);
    }
    let pushed = |branch: &str| {
        git(path, &["switch", "--quiet", "--create", branch, "main"]);
        git(path, &["commit", "--quiet", "--allow-empty", "-m", branch]);
        git(path, &["push", "--quiet", "origin", branch]);
        git(path, &["push", "--quiet", "mirror", branch]);
        let at = rev(path, "HEAD");
        git(path, &["switch", "--quiet", "main"]);
        at
    };
    let on = |bare: &tempfile::TempDir| stdout(&furca(bare.path(), &["branch"]));

    // With the pushed one its commit goes too: said before anything has.
    let at = pushed("topic");
    let both = ["branch", "delete", "topic", "--remote", "origin"];
    stdout(&furca(
        path,
        &["branch", "delete", "topic", "--remote", "mirror", "--force"],
    ));
    git(path, &["branch", "topic", &at]);
    let error = refusal(&furca(path, &both));
    assert!(error.contains("topic holds 1 commit"), "{error}");
    assert!(on(&origin).contains("topic"), "nothing went");
    let deleted = stdout(&furca(path, &[&both[..], &["--force"]].concat()));
    let short = &at[..7];
    assert_eq!(
        deleted.trim(),
        format!(
            "Deleted topic, which was at {short}.\n\
             Deleted origin/topic, which was at {short}; the 1 commit only it held is on no branch now."
        )
    );
    assert!(!on(&origin).contains("topic"));

    // The branch HEAD is on keeps the one on the remote as well.
    pushed("busy");
    git(path, &["switch", "--quiet", "busy"]);
    let kept = refusal(&furca(
        path,
        &["branch", "delete", "busy", "--all-remotes", "--force"],
    ));
    assert!(kept.contains("checked out"), "{kept}");
    assert!(on(&origin).contains("busy"));
    git(path, &["switch", "--quiet", "main"]);
    git(path, &["branch", "--delete", "--force", "busy"]);

    // One only remotes have, named the way they are listed here.
    let told = refusal(&furca(path, &["branch", "delete", "origin/busy"]));
    assert!(
        told.contains("furca branch delete busy --remote origin"),
        "{told}"
    );
    let gone = json(&furca(
        path,
        &[
            "branch",
            "delete",
            "busy",
            "--all-remotes",
            "--force",
            "--json",
        ],
    ));
    assert!(gone.get("name").is_none(), "there was none here: {gone}");
    let names: Vec<&str> = gone["remotes"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|each| each["name"].as_str())
        .collect();
    assert_eq!(names, ["mirror/busy", "origin/busy"]);
    assert_eq!(gone["remotes"][0]["lost"], 0, "origin still had it");
    assert_eq!(gone["remotes"][1]["lost"], 1);
    let none = refusal(&furca(path, &["branch", "delete", "busy", "--all-remotes"]));
    assert!(none.contains("nor on any remote"), "{none}");
}

#[test]
fn a_remote_branch_is_checked_out_as_a_local_one_and_a_tag_only_on_no_branch() {
    let dir = repo_with(&["first"]);
    let path = dir.path();
    let origin = bare_repo();
    let url = origin.path().to_str().expect("utf-8");
    git(path, &["remote", "add", "origin", url]);
    git(path, &["push", "--quiet", "origin", "main:feature"]);
    git(path, &["fetch", "--quiet", "origin"]);
    git(path, &["tag", "v1"]);

    let switched = json(&furca(path, &["checkout", "origin/feature", "--json"]));
    assert_eq!(switched["branch"], "feature");
    assert_eq!(switched["created"], true);
    assert_eq!(switched["upstream"], "origin/feature");

    let error = refusal(&furca(path, &["checkout", "v1"]));
    assert!(error.contains("v1 is no branch here"), "{error}");
    let detached = json(&furca(path, &["checkout", "--detach", "v1", "--json"]));
    assert!(detached["branch"].is_null(), "{detached}");
    assert_eq!(detached["commit"], rev(path, "v1").as_str());
}

#[test]
fn tags_are_made_listed_pushed_and_taken_away_here_and_there() {
    let dir = repo_with(&["first"]);
    let path = dir.path();
    // furca's own git reads the machine's configuration, and an annotated tag
    // needs a tagger: a CI runner has none.
    git(path, &["config", "user.name", "Ada Author"]);
    git(path, &["config", "user.email", "ada@example.com"]);
    let head = rev(path, "HEAD");

    let annotated = json(&furca(
        path,
        &["tag", "create", "v1.0.0", "-m", "Release 1.0.0", "--json"],
    ));
    assert_eq!(annotated["name"], "v1.0.0");
    assert_eq!(annotated["annotated"], true);
    assert_eq!(annotated["target"], head.as_str());
    let plain = stdout(&furca(path, &["tag", "create", "bookmark"]));
    assert_eq!(plain.trim(), format!("Tagged {} bookmark.", &head[..7]));
    let listed = stdout(&furca(path, &["tag"]));
    let short = &head[..7];
    assert_eq!(
        listed.trim(),
        format!("{short} bookmark\n{short} v1.0.0 (annotated)")
    );

    let origin = bare_repo();
    let url = origin.path().to_str().expect("utf-8");
    git(path, &["remote", "add", "origin", url]);
    let pushed = json(&furca(path, &["tag", "push", "v1.0.0", "--json"]));
    assert_eq!(pushed["pushed"][0]["remote"], "origin");
    assert_eq!(rev(origin.path(), "v1.0.0^{commit}"), head);

    let gone = json(&furca(
        path,
        &["tag", "delete", "v1.0.0", "--remote", "origin", "--json"],
    ));
    assert_eq!(gone["deleted"]["name"], "v1.0.0");
    assert_eq!(gone["remotes"][0]["deleted"], true);
    assert_eq!(
        rev(origin.path(), "v1.0.0"),
        "v1.0.0",
        "origin has it no more"
    );
    let deleted = stdout(&furca(path, &["tag", "delete", "bookmark"]));
    assert_eq!(
        deleted.trim(),
        format!("Deleted bookmark, which was at {short}.")
    );
}

/// A repository whose `feature` and `main` rewrite the same line of `f.txt`,
/// each its own way, with `HEAD` on `main` - configured itself, since the
/// commits `furca continue` makes are made by its own git.
fn parted() -> tempfile::TempDir {
    let dir = repo_with(&[]);
    let path = dir.path();
    for (key, value) in [
        ("user.name", "Ada Author"),
        ("user.email", "ada@example.com"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
        ("merge.ff", "true"),
    ] {
        git(path, &["config", key, value]);
    }
    std::fs::write(path.join("f.txt"), "one\ntwo\nthree\n").expect("write");
    git(path, &["add", "f.txt"]);
    git(path, &["commit", "--quiet", "-m", "feat: start"]);
    git(path, &["switch", "--quiet", "--create", "feature"]);
    std::fs::write(path.join("f.txt"), "one\nTWO\nthree\n").expect("write");
    git(path, &["commit", "--quiet", "-am", "feat: shout"]);
    git(path, &["switch", "--quiet", "main"]);
    std::fs::write(path.join("f.txt"), "one\n2\nthree\n").expect("write");
    git(path, &["commit", "--quiet", "-am", "feat: number"]);
    dir
}

#[test]
fn a_merge_stopped_halfway_answers_no_and_is_resolved_and_continued() {
    let dir = parted();
    let path = dir.path();

    let stopped = furca(path, &["merge", "feature", "--json"]);
    assert_eq!(
        stopped.status.code(),
        Some(1),
        "a stop is a no, not an error"
    );
    let stepped: serde_json::Value = serde_json::from_slice(&stopped.stdout).expect("valid JSON");
    assert_eq!(stepped["operation"], "merge");
    assert_eq!(stepped["conflicts"][0]["path"], "f.txt");
    assert_eq!(stepped["conflicts"][0]["kind"], "both-modified");

    let listed = furca(path, &["conflicts", "--json"]);
    assert_eq!(listed.status.code(), Some(1), "something is in conflict");
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout).expect("JSON");
    assert_eq!(listed["halfway"]["operation"], "merge");
    assert_eq!(listed["halfway"]["message"], "Merge branch 'feature'");
    assert_eq!(listed["halfway"]["can_skip"], false);

    let shown = furca(path, &["conflicts", "f.txt"]);
    let text = String::from_utf8(shown.stdout).expect("utf-8");
    assert!(
        text.contains("<<<<<<< ours\n2\n||||||| base\ntwo\n=======\nTWO\n>>>>>>> theirs"),
        "{text}"
    );

    let early = furca(path, &["continue"]);
    assert_eq!(early.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&early.stderr).contains("still in conflict"));
    let marked = furca(path, &["resolve", "f.txt"]);
    assert_eq!(
        marked.status.code(),
        Some(2),
        "git's markers are still there"
    );

    let resolved = json(&furca(
        path,
        &["resolve", "f.txt", "--take", "both", "--json"],
    ));
    assert_eq!(resolved["took"], "blocks");
    assert_eq!(resolved["each"], "both");
    assert_eq!(resolved["left"].as_array().map(Vec::len), Some(0));
    assert_eq!(
        std::fs::read_to_string(path.join("f.txt")).expect("read"),
        "one\n2\nTWO\nthree\n"
    );
    assert_eq!(furca(path, &["conflicts"]).status.code(), Some(0));

    let done = json(&furca(path, &["continue", "--json"]));
    assert!(done["operation"].is_null());
    assert_eq!(
        done["made"], 2,
        "the merge commit and the commit it brought"
    );
    let abort = furca(path, &["abort"]);
    assert_eq!(abort.status.code(), Some(2), "nothing is halfway any more");
}

#[test]
fn a_pick_and_a_revert_make_commits_and_an_abort_puts_a_merge_back() {
    let dir = parted();
    let path = dir.path();
    let main = rev(path, "main");

    let merging = furca(path, &["merge", "feature"]);
    assert_eq!(merging.status.code(), Some(1));
    let aborted = stdout(&furca(path, &["abort"]));
    assert_eq!(
        aborted.trim(),
        format!("Aborted: main is at {}, as it was.", &main[..7])
    );

    std::fs::write(path.join("g.txt"), "g\n").expect("write");
    git(path, &["switch", "--quiet", "feature"]);
    git(path, &["add", "g.txt"]);
    git(path, &["commit", "--quiet", "-m", "feat: add g"]);
    git(path, &["switch", "--quiet", "main"]);
    let picked = stdout(&furca(path, &["cherry-pick", "feature"]));
    assert!(
        picked.starts_with("Picked 1 commit: main is at "),
        "{picked}"
    );
    assert!(path.join("g.txt").exists());

    let reverted = stdout(&furca(path, &["revert", "HEAD"]));
    assert!(
        reverted.starts_with("Reverted with 1 commit: "),
        "{reverted}"
    );
    assert!(!path.join("g.txt").exists());
}

#[test]
fn a_rebase_is_planned_replayed_by_a_todo_list_squashed_and_absorbed_into() {
    let dir = parted();
    let path = dir.path();
    for name in ["a", "b", "c"] {
        std::fs::write(path.join(format!("{name}.txt")), format!("{name}\n")).expect("write");
        git(path, &["add", "--all"]);
        git(
            path,
            &["commit", "--quiet", "-m", &format!("feat: add {name}")],
        );
    }
    let (a, b, c) = (rev(path, "HEAD~2"), rev(path, "HEAD~1"), rev(path, "HEAD"));

    let text = stdout(&furca(path, &["rebase", "HEAD~3", "--plan"]));
    assert!(
        text.starts_with("3 commits to replay on ") && text.contains("feat: add b"),
        "{text}"
    );
    let plan = json(&furca(path, &["rebase", "HEAD~3", "--plan", "--json"]));
    assert_eq!(plan["branch"], "main");
    assert_eq!(plan["steps"][0]["commit"]["id"], a.as_str());
    assert_eq!(plan["steps"][2]["message"], "feat: add c");
    assert_eq!(plan["steps"][0]["pushed"], false);

    let lists = tempfile::tempdir().expect("temp dir");
    let short = lists.path().join("short.json");
    std::fs::write(
        &short,
        format!(r#"[{{"commit": "{a}", "action": "pick"}}]"#),
    )
    .expect("write");
    let left_out = furca(
        path,
        &["rebase", "HEAD~3", "--todo", short.to_str().expect("utf-8")],
    );
    assert_eq!(left_out.status.code(), Some(2));
    assert!(refusal(&left_out).contains("leaves out"));

    let todo = lists.path().join("todo.json");
    std::fs::write(
        &todo,
        format!(
            r#"[
                {{"commit": "{c}", "action": "reword", "message": "feat: add c before the rest"}},
                {{"commit": "{a}", "action": "pick"}},
                {{"commit": "{b}", "action": "fixup"}}
            ]"#
        ),
    )
    .expect("write");
    let replayed = json(&furca(
        path,
        &[
            "rebase",
            "HEAD~3",
            "--todo",
            todo.to_str().expect("utf-8"),
            "--json",
        ],
    ));
    assert!(replayed["operation"].is_null(), "{replayed}");
    assert_eq!(replayed["made"], 2);
    assert!(path.join("b.txt").exists());

    std::fs::write(path.join("c.txt"), "c\nand more\n").expect("write");
    git(path, &["add", "c.txt"]);
    let absorbed = stdout(&furca(path, &["absorb", "HEAD~1"]));
    assert!(
        absorbed.starts_with("Absorbed, and 2 commits rewritten: main is at "),
        "{absorbed}"
    );
    let nothing = furca(path, &["absorb", "HEAD~1"]);
    assert_eq!(nothing.status.code(), Some(2));
    assert!(refusal(&nothing).contains("nothing to absorb"));

    let squashed = stdout(&furca(
        path,
        &["squash", "HEAD~1", "-m", "feat: add three files"],
    ));
    assert!(
        squashed.starts_with("Squashed into one commit: main is at "),
        "{squashed}"
    );
    let log = json(&furca(path, &["log", "--json"]));
    assert_eq!(log["commits"][0]["subject"], "feat: add three files");
    assert_eq!(log["commits"][1]["subject"], "feat: number");

    let whole = furca(path, &["rebase", "--root"]);
    assert_eq!(whole.status.code(), Some(2));
    assert!(refusal(&whole).contains("--plan or --todo"));
}

#[test]
fn a_rebase_onto_a_branch_stops_at_a_conflict_and_is_aborted() {
    let dir = parted();
    let path = dir.path();
    let main = rev(path, "main");

    let stopped = furca(path, &["rebase", "feature", "--json"]);
    assert_eq!(stopped.status.code(), Some(1), "a stop is a no");
    let stepped: serde_json::Value = serde_json::from_slice(&stopped.stdout).expect("valid JSON");
    assert_eq!(stepped["operation"], "rebase");
    assert_eq!(stepped["conflicts"][0]["path"], "f.txt");

    let listed = furca(path, &["conflicts"]);
    let text = String::from_utf8(listed.stdout).expect("utf-8");
    assert!(
        text.starts_with("A rebase is halfway on main, at step 1 of 1"),
        "{text}"
    );

    let aborted = stdout(&furca(path, &["abort"]));
    assert_eq!(
        aborted.trim(),
        format!("Aborted: main is at {}, as it was.", &main[..7])
    );
}

/// A repository called `app` in a temp directory of its own, so the worktrees
/// beside it are in there too.
fn app_with(commits: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let app = dir.path().join("app");
    std::fs::create_dir(&app).expect("a folder");
    git(&app, &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(
        app.join(".git/info/exclude"),
        ".no-config
",
    )
    .expect("exclude");
    for message in commits {
        git(&app, &["commit", "--quiet", "--allow-empty", "-m", message]);
    }
    (dir, app)
}

#[test]
fn worktrees_are_added_listed_and_removed() {
    let (dir, app) = app_with(&["first"]);
    let beside = dir.path().join("app.worktrees");

    let mistyped = furca(&app, &["worktree", "add", "topc"]);
    assert_eq!(mistyped.status.code(), Some(2));
    assert!(
        refusal(&mistyped).contains("there is no branch topc here or on a remote: --from main"),
        "{}",
        refusal(&mistyped)
    );

    let text = stdout(&furca(
        &app,
        &["worktree", "add", "feature/x", "--from", "main"],
    ));
    assert!(text.starts_with("Checked out feature/x in "), "{text}");
    assert!(beside.join("feature-x").join(".git").exists());

    // On no branch, at a path of its own.
    let old = dir.path().join("old");
    let made = json(&furca(
        &app,
        &[
            "worktree",
            "add",
            "--detach",
            "main",
            old.to_str().expect("utf-8"),
            "--json",
        ],
    ));
    assert!(made["branch"].is_null(), "{made}");
    assert!(old.join(".git").exists());

    let list = json(&furca(&app, &["worktree", "--json"]));
    let list = list.as_array().expect("a list");
    assert_eq!(list.len(), 3);
    assert_eq!(
        (&list[0]["main"], &list[0]["current"]),
        (&true.into(), &true.into())
    );
    let text = stdout(&furca(&app, &["worktree"]));
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("* "), "{text}");
    assert!(lines[0].ends_with("main worktree"), "{text}");
    assert!(lines[1].contains(" feature/x  "), "{text}");
    assert!(lines[2].contains(" (no branch)  "), "{text}");

    let linked = beside.join("feature-x");
    std::fs::write(
        linked.join("notes.txt"),
        "mine
",
    )
    .expect("write");
    let refused = furca(&app, &["worktree", "remove", "feature/x"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(
        refusal(&refused).contains("holds 1 change that is not committed"),
        "{}",
        refusal(&refused)
    );
    let text = stdout(&furca(
        &app,
        &["worktree", "remove", "feature/x", "--force"],
    ));
    assert!(text.contains("The branch feature/x stays."), "{text}");
    assert!(!beside.exists());
    stdout(&furca(&app, &["worktree", "remove", "old"]));
    assert!(!old.exists());
}

#[test]
fn start_begins_a_branch_in_a_worktree_once() {
    let (dir, app) = app_with(&["first"]);
    let text = stdout(&furca(&app, &["start", "fix/the-footer"]));
    assert!(
        text.starts_with("Started fix/the-footer from main, in "),
        "{text}"
    );
    let linked = dir.path().join("app.worktrees").join("fix-the-footer");
    assert!(linked.join(".git").exists());

    // Asked again, and from inside it: it is there already.
    let again = json(&furca(&linked, &["start", "fix/the-footer", "--json"]));
    assert_eq!(again["made"], false);
    assert_eq!(again["branch"], "fix/the-footer");
    assert_eq!(again["worktree"]["current"], true);
    assert!(again["from"].is_null());
    assert!(again["task"].is_null());

    // A branch that is here starts where it is.
    git(&app, &["branch", "here"]);
    let refused = refusal(&furca(&app, &["start", "here", "--from", "main"]));
    assert!(
        refused.contains("there is a branch here already"),
        "{refused}"
    );
}

#[test]
fn submodules_say_where_they_are() {
    let (dir, app) = app_with(&["first"]);
    assert_eq!(
        stdout(&furca(&app, &["submodule"])),
        "No submodules
"
    );

    let lib = dir.path().join("lib");
    std::fs::create_dir(&lib).expect("a folder");
    git(&lib, &["init", "--quiet", "--initial-branch=main"]);
    git(&lib, &["commit", "--quiet", "--allow-empty", "-m", "lib"]);
    let from = lib.to_str().expect("utf-8").replace('\\', "/");
    git(
        &app,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "--quiet",
            &from,
            "libs/core",
        ],
    );
    let pinned = rev(&lib, "HEAD");
    let text = stdout(&furca(&app, &["submodule"]));
    assert_eq!(
        text,
        format!(
            "libs/core  main at {}
",
            &pinned[..7]
        )
    );

    let inside = app.join("libs/core");
    git(
        &inside,
        &["commit", "--quiet", "--allow-empty", "-m", "ours"],
    );
    let value = json(&furca(&app, &["submodule", "--json"]));
    assert_eq!(value[0]["path"], "libs/core");
    assert_eq!(value[0]["recorded"], pinned);
    assert_eq!(value[0]["ahead"], 1);
    assert_eq!(value[0]["adrift"], 0);

    let text = stdout(&furca(&app, &["submodule", "update", "libs/core"]));
    assert!(
        text.starts_with("libs/core  ") && text.trim_end().ends_with(&pinned[..7]),
        "{text}"
    );
    let text = stdout(&furca(&app, &["submodule", "update"]));
    assert_eq!(
        text,
        "Every submodule is at the commit recorded for it
"
    );
}
