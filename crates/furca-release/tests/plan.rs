//! The plan on repositories built by `git` in a temp directory, with the
//! registries and the record played by fakes: no network, no rigger, no
//! repository of the author's.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use furca_release::{
    Error, Origin, Plan, Reading, Record, Registries, Registry, Release, Shipped, Sources, Stage,
    Status, Unanswered,
};
use semver::Version;

/// The moment every plan here is made at, and the day commits are dated
/// against.
const NOW: u64 = 1_790_000_000;
const DAY: u64 = 86_400;

struct Repo {
    dir: tempfile::TempDir,
}

impl Repo {
    /// A released project: one crate and its npm wrapper at 0.2.0, tagged,
    /// with a dependency update a day old and a feature and a fix since.
    fn released() -> Repo {
        let repo = Repo::empty();
        repo.write("Cargo.toml", CARGO);
        repo.write("npm/package.json", NPM);
        repo.write("README.md", README);
        repo.write(
            "CHANGELOG.md",
            "# Changelog\n\n## [0.2.0] - 2026-09-01\n\n- First\n",
        );
        repo.write(".github/workflows/ci.yml", "name: CI\n");
        repo.write(".github/workflows/publish.yml", PUBLISH);
        repo.write("docs/adr/0001-a.md", "Since v0.1.0 the CLI prints JSON.\n");
        repo.write("release.toml", RELEASE);
        repo.commit("chore: found the project", NOW - 30 * DAY);
        repo.git(&["tag", "-a", "v0.2.0", "-m", "v0.2.0"], NOW - 30 * DAY);
        repo.commit("chore(deps): update the toolchain", NOW - DAY);
        repo.commit("feat: add a command", NOW - DAY);
        repo.commit("fix: keep the order\n\nThe body says why.", NOW - DAY);
        repo
    }

    fn empty() -> Repo {
        let repo = Repo {
            dir: tempfile::tempdir().expect("temp dir"),
        };
        repo.git(&["init", "--quiet", "--initial-branch=main"], NOW);
        repo
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, path: &str, text: &str) {
        let full = self.path().join(path);
        std::fs::create_dir_all(full.parent().expect("a parent")).expect("dirs");
        std::fs::write(full, text).expect("write");
    }

    fn commit(&self, message: &str, at: u64) {
        self.git(&["add", "--all"], at);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", message], at);
    }

    fn git(&self, args: &[&str], at: u64) {
        let empty = self.path().join(".git-no-config");
        std::fs::write(&empty, "").expect("empty config");
        let date = format!("{at} +0000");
        let output = Command::new("git")
            .args(args)
            .current_dir(self.path())
            .env("GIT_CONFIG_GLOBAL", &empty)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Ada Author")
            .env("GIT_AUTHOR_EMAIL", "ada@example.com")
            .env("GIT_COMMITTER_NAME", "Ada Author")
            .env("GIT_COMMITTER_EMAIL", "ada@example.com")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .expect("git runs");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn plan(&self, registries: &dyn Registries, record: Option<&dyn Record>) -> Plan {
        Release::open(self.path())
            .expect("the repository opens")
            .plan(&Sources {
                registries: Some(registries),
                record,
                now: UNIX_EPOCH + Duration::from_secs(NOW),
            })
            .expect("a plan")
    }
}

const CARGO: &str = r#"[package]
name = "demo"
version = "0.2.0"
edition = "2024"
description = "A demo that does one thing."
readme = "README.md"
"#;

const NPM: &str = r#"{
  "name": "demo-cli",
  "version": "0.2.0",
  "demo": { "binary": "v0.2.0" },
  "description": "A demo that does one thing."
}
"#;

const README: &str = r#"# demo

![banner](https://example.com/banner.svg)

```console
$ demo --version
demo 0.2.0
```

Pin a release with `DEMO_VERSION=v0.2.0`.
"#;

const RELEASE: &str = r#"[project]
name = "demo"
changelog = "CHANGELOG.md"
manifests = ["Cargo.toml", "npm/package.json"]
as_written = ["docs/adr/"]

[gate]
commands = ["cargo test"]

[ci]
provider = "github"
workflow = "ci.yml"
publish = "publish.yml"

[[package]]
registry = "crates"
name = "demo"
manifest = "Cargo.toml"

[[package]]
registry = "npm"
name = "demo-cli"
manifest = "npm/package.json"
wraps = "demo"

[post.deploy]
"#;

/// A publish workflow a pushed `v*` tag starts.
const PUBLISH: &str = "name: Publish\non:\n  push:\n    tags: ['v*']\n  workflow_dispatch:\n";

/// Registries that hold what the test says, and count the questions.
struct Held {
    crates: Result<Option<Vec<&'static str>>, &'static str>,
    npm: Result<Option<Vec<&'static str>>, &'static str>,
    asked: RefCell<usize>,
}

impl Held {
    fn released() -> Held {
        Held {
            crates: Ok(Some(vec!["0.1.0", "0.2.0"])),
            npm: Ok(Some(vec!["0.1.0", "0.2.0"])),
            asked: RefCell::new(0),
        }
    }
}

impl Registries for Held {
    fn versions(
        &self,
        registry: Registry,
        _name: &str,
    ) -> Result<Option<Vec<Version>>, Unanswered> {
        *self.asked.borrow_mut() += 1;
        let held = match registry {
            Registry::Crates => &self.crates,
            Registry::Npm => &self.npm,
        };
        match held {
            Ok(Some(versions)) => Ok(Some(
                versions
                    .iter()
                    .map(|v| Version::parse(v).unwrap())
                    .collect(),
            )),
            Ok(None) => Ok(None),
            Err(why) => Err(Unanswered::refusal(*why)),
        }
    }
}

/// A record whose stage is whatever the test says.
struct Aimed(&'static str);

/// A record with several stages assembled, the first of them to go out first.
struct Assembled(&'static [&'static str]);

fn stage(version: &str) -> Stage {
    Stage {
        version: Version::parse(version).unwrap(),
        title: "Demo stage".to_owned(),
    }
}

impl Record for Aimed {
    fn read(&self, name: &str, root: &Path) -> Reading {
        assert_eq!(name, "demo");
        assert!(root.is_dir());
        Reading::Read {
            stage: stage(self.0),
            together: Vec::new(),
            milestone: Some(Version::new(2, 0, 0)),
        }
    }

    fn shipped(
        &self,
        _name: &str,
        _root: &Path,
        _shipped: &Shipped,
    ) -> Result<Vec<String>, String> {
        Err("a plan writes nothing".to_owned())
    }

    fn given_up(&self, _name: &str, _root: &Path, _line: &str) -> Result<(), String> {
        Err("a plan writes nothing".to_owned())
    }
}

impl Record for Assembled {
    fn read(&self, _name: &str, _root: &Path) -> Reading {
        Reading::Read {
            stage: stage(self.0[0]),
            together: self.0[1..].iter().map(|s| stage(s)).collect(),
            milestone: None,
        }
    }

    fn shipped(
        &self,
        _name: &str,
        _root: &Path,
        _shipped: &Shipped,
    ) -> Result<Vec<String>, String> {
        Err("a plan writes nothing".to_owned())
    }

    fn given_up(&self, _name: &str, _root: &Path, _line: &str) -> Result<(), String> {
        Err("a plan writes nothing".to_owned())
    }
}

fn status(plan: &Plan, name: &str) -> Status {
    find(plan, name).status
}

fn find<'p>(plan: &'p Plan, name: &str) -> &'p furca_release::Check {
    plan.checks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {:?}", plan.checks))
}

fn failing(plan: &Plan) -> Vec<&'static str> {
    plan.checks
        .iter()
        .filter(|c| c.status == Status::Fail)
        .map(|c| c.name)
        .collect()
}

#[test]
fn a_feature_since_the_tag_proposes_the_next_minor_and_is_ready() {
    let repo = Repo::released();
    let held = Held::released();
    let plan = repo.plan(&held, None);

    assert!(plan.ready, "{:#?}", plan.checks);
    assert_eq!(plan.released, Some(Version::new(0, 2, 0)));
    let proposed = plan.proposed.as_ref().expect("a proposal");
    assert_eq!(proposed.version, Version::new(0, 3, 0));
    assert_eq!(proposed.source, Origin::Commits);
    assert_eq!(proposed.tag, "v0.3.0");
    assert_eq!(plan.tally.total, 3);
    assert_eq!((plan.tally.features, plan.tally.fixes), (1, 1));
    assert_eq!(
        find(&plan, "commits").summary,
        "3 commits since v0.2.0: 1 feature, 1 fix, 1 other"
    );
    assert_eq!(status(&plan, "record"), Status::Skip);
    assert_eq!(*held.asked.borrow(), 2, "one question per package");

    // The bump rewrites both manifests and every mention of the last
    // release outside the history.
    let edits: Vec<(String, String, String)> = plan
        .steps
        .bump
        .iter()
        .map(|e| (e.path.clone(), e.at.clone(), e.to.clone()))
        .collect();
    for expected in [
        ("Cargo.toml", "package.version", "0.3.0"),
        ("npm/package.json", "version", "0.3.0"),
        ("npm/package.json", "line 4", "v0.3.0"),
        ("README.md", "line 7", "demo 0.3.0"),
        ("README.md", "line 10", "v0.3.0"),
    ] {
        assert!(
            edits
                .iter()
                .any(|(p, a, t)| (p.as_str(), a.as_str(), t.as_str()) == expected),
            "no edit {expected:?} in {edits:#?}"
        );
    }
    assert!(
        !edits.iter().any(|(p, _, _)| p.starts_with("docs/adr/")),
        "the ADRs are history: {edits:#?}"
    );
    assert_eq!(plan.steps.commit.as_deref(), Some("chore(release): v0.3.0"));
    assert_eq!(plan.steps.gate, ["cargo test"]);
}

#[test]
fn only_fixes_since_the_tag_propose_a_patch() {
    let repo = Repo::released();
    repo.git(&["tag", "-a", "v0.3.0", "-m", "v0.3.0"], NOW - DAY);
    repo.write("Cargo.toml", &CARGO.replace("0.2.0", "0.3.0"));
    repo.write("npm/package.json", &NPM.replace("0.2.0", "0.3.0"));
    repo.write("README.md", &README.replace("0.2.0", "0.3.0"));
    repo.write(
        "CHANGELOG.md",
        "# Changelog\n\n## [0.3.0] - 2026-09-20\n\n## [0.2.0] - 2026-09-01\n",
    );
    repo.commit("fix: one more thing", NOW - DAY + 60);
    let held = Held {
        crates: Ok(Some(vec!["0.2.0", "0.3.0"])),
        npm: Ok(Some(vec!["0.2.0", "0.3.0"])),
        asked: RefCell::new(0),
    };

    let plan = repo.plan(&held, None);
    assert!(plan.ready, "{:#?}", plan.checks);
    assert_eq!(
        plan.proposed.map(|p| p.version),
        Some(Version::new(0, 3, 1))
    );
}

#[test]
fn the_record_names_the_number_and_the_free_one_is_taken_when_it_cannot_be() {
    let repo = Repo::released();
    let held = Held::released();

    let plan = repo.plan(&held, Some(&Aimed("0.3.0")));
    assert!(plan.ready, "{:#?}", plan.checks);
    assert_eq!(
        plan.proposed.as_ref().map(|p| p.source),
        Some(Origin::Record)
    );
    assert_eq!(status(&plan, "record"), Status::Pass);

    // A stage before it never went out, or the commits are more than it says:
    // the release takes the next free number and says so.
    for aimed in ["0.4.0", "0.2.1"] {
        let plan = repo.plan(&held, Some(&Aimed(aimed)));
        assert!(plan.ready, "{:#?}", plan.checks);
        assert_eq!(
            plan.proposed.as_ref().map(|p| p.version.clone()),
            Some(Version::new(0, 3, 0))
        );
        let number = find(&plan, "number");
        assert_eq!(number.status, Status::Warn, "{number:?}");
        assert!(number.details[0].contains(aimed), "{number:?}");
    }
}

#[test]
fn versions_that_are_assembled_go_out_together_under_the_first_number() {
    let repo = Repo::released();
    let plan = repo.plan(&Held::released(), Some(&Assembled(&["0.3.0", "0.4.0"])));
    assert!(plan.ready, "{:#?}", plan.checks);
    assert_eq!(
        plan.proposed.as_ref().map(|p| p.version.clone()),
        Some(Version::new(0, 3, 0))
    );
    assert_eq!(plan.together.len(), 1);
    let record = find(&plan, "record");
    assert_eq!(record.summary, "2 stages are assembled and go out together");
    assert_eq!(
        record.details,
        ["v0.3.0 \"Demo stage\"", "v0.4.0 \"Demo stage\""]
    );
}

/// The branch `next` puts out early builds of the next major version, and
/// nothing of the stable line moves with them.
#[test]
fn the_branch_next_proposes_an_early_build() {
    let repo = Repo::released();
    repo.git(&["checkout", "--quiet", "-b", "next"], NOW);
    let held = Held::released();

    // The record may lead further than the next major version.
    let plan = repo.plan(&held, Some(&Aimed("0.3.0")));
    assert_eq!(
        plan.proposed.as_ref().map(|p| p.tag.as_str()),
        Some("v2.0.0-alpha.1")
    );
    let plan = repo.plan(&held, None);
    let proposed = plan.proposed.as_ref().expect("a proposal");
    assert_eq!(proposed.tag, "v1.0.0-alpha.1");
    assert_eq!(proposed.source, Origin::Next);
    assert!(plan.stage.is_none(), "it closes no stage");
    assert_eq!(
        failing(&plan),
        ["trigger"],
        "a tag that publishes packages would publish an early build: {:#?}",
        plan.checks
    );

    repo.write(
        ".github/workflows/publish.yml",
        &PUBLISH.replace("['v*']", "['v*', '!v*-*']"),
    );
    repo.commit("ci: keep early builds out of the registries", NOW - DAY);
    let plan = repo.plan(&held, None);
    assert!(plan.ready, "{:#?}", plan.checks);
    assert!(plan.steps.publish.is_empty(), "{:#?}", plan.steps.publish);
    assert!(plan.steps.post.deploy.is_none());
    assert!(plan.steps.ci.publish.is_none());
    assert!(
        plan.steps.bump.iter().all(|edit| edit.path != "README.md"),
        "whoever reads it is on the stable release: {:#?}",
        plan.steps.bump
    );

    // The one after it counts on, tells only what is new, and starts from
    // files that say the one before.
    for (path, text) in [("Cargo.toml", CARGO), ("npm/package.json", NPM)] {
        repo.write(path, &text.replace("0.2.0", "1.0.0-alpha.1"));
    }
    repo.commit("chore(release): v1.0.0-alpha.1", NOW - DAY + 60);
    repo.git(
        &["tag", "-a", "v1.0.0-alpha.1", "-m", "v1.0.0-alpha.1"],
        NOW - DAY + 60,
    );
    assert!(repo.plan(&held, None).proposed.is_none(), "nothing is new");
    repo.commit("feat!: turn it around", NOW - DAY + 120);
    let plan = repo.plan(&held, None);
    assert!(plan.ready, "{:#?}", plan.checks);
    assert_eq!(
        plan.proposed.as_ref().map(|p| p.tag.as_str()),
        Some("v1.0.0-alpha.2")
    );
    assert_eq!(plan.changes.len(), 1, "{:#?}", plan.changes);
    // Begun, it leads where it did, whatever the record has in mind.
    assert_eq!(
        repo.plan(&held, Some(&Aimed("0.3.0")))
            .proposed
            .map(|p| p.tag),
        Some("v1.0.0-alpha.2".to_owned())
    );

    // A stable release the branch has not merged is worth a word.
    repo.git(&["checkout", "--quiet", "main"], NOW);
    repo.commit("fix: mend it", NOW - DAY + 180);
    repo.git(&["tag", "-a", "v0.2.1", "-m", "v0.2.1"], NOW - DAY + 180);
    repo.git(&["checkout", "--quiet", "next"], NOW);
    let number = repo.plan(&held, None);
    let number = find(&number, "number");
    assert_eq!(number.status, Status::Warn);
    assert!(
        number.details[0].contains("v0.2.1 is not merged"),
        "{number:?}"
    );

    // And the milestone itself, once it is on the stable line, takes the
    // number its early builds led to, over all that is new since the last
    // stable release.
    repo.git(&["checkout", "--quiet", "main"], NOW);
    repo.git(&["merge", "--quiet", "--no-edit", "next"], NOW - DAY + 240);
    let plan = repo.plan(&held, None);
    assert_eq!(
        plan.proposed.as_ref().map(|p| p.tag.as_str()),
        Some("v1.0.0"),
        "{:#?}",
        plan.checks
    );
    assert_eq!(
        status(&plan, "manifests"),
        Status::Pass,
        "{:#?}",
        plan.checks
    );
    assert_eq!(plan.changes.len(), 3, "{:#?}", plan.changes);
}

#[test]
fn a_number_a_registry_has_seen_is_taken_even_without_a_tag() {
    let repo = Repo::released();
    let held = Held {
        crates: Ok(Some(vec!["0.1.0", "0.2.0", "0.3.0"])),
        npm: Ok(Some(vec!["0.1.0", "0.2.0"])),
        asked: RefCell::new(0),
    };
    let plan = repo.plan(&held, Some(&Aimed("0.3.0")));
    let number = find(&plan, "number");
    assert_eq!(number.status, Status::Warn, "{number:?}");
    assert!(number.summary.starts_with("v0.4.0 is free"), "{number:?}");
    assert!(number.details[0].contains("is out already"), "{number:?}");
    assert_eq!(status(&plan, "registries"), Status::Warn);
}

#[test]
fn a_registry_that_cannot_be_asked_leaves_the_number_unproven() {
    let repo = Repo::released();
    let held = Held {
        crates: Err("crates.io did not answer: timed out"),
        npm: Ok(Some(vec!["0.2.0"])),
        asked: RefCell::new(0),
    };
    let plan = repo.plan(&held, None);
    assert_eq!(failing(&plan), ["registries"]);
    assert!(!plan.ready);
}

#[test]
fn a_package_no_registry_has_seen_is_published_by_hand_first() {
    let repo = Repo::released();
    let held = Held {
        crates: Ok(Some(vec!["0.2.0"])),
        npm: Ok(None),
        asked: RefCell::new(0),
    };
    let plan = repo.plan(&held, None);
    assert!(
        plan.ready,
        "a first publish is not a failure: {:#?}",
        plan.checks
    );
    assert_eq!(status(&plan, "registries"), Status::Warn);
    let npm = plan
        .steps
        .publish
        .iter()
        .find(|p| p.name == "demo-cli")
        .expect("the wrapper is published");
    assert!(npm.first);
}

#[test]
fn a_stale_version_in_a_text_stops_the_release_and_history_does_not() {
    let repo = Repo::released();
    repo.write(
        "docs/guide.md",
        "Install with DEMO_VERSION=v0.1.0.\n\
         <!-- historical versions -->\n\
         Since v0.1.0 it prints JSON.\n\
         <!-- /historical versions -->\n\
         The window arrives in v0.9.0. Pin any tag, vX.Y.Z.\n",
    );
    repo.commit("docs: a guide", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);

    assert_eq!(failing(&plan), ["texts"], "{:#?}", plan.checks);
    let texts = find(&plan, "texts");
    assert_eq!(texts.details, ["docs/guide.md:1: v0.1.0"], "{texts:?}");

    repo.write(
        "docs/guide.md",
        "<!-- historical versions -->\nSince v0.1.0.\n",
    );
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(
        find(&plan, "texts").details,
        ["docs/guide.md:1: a historical-versions block opens here and never closes"]
    );
}

#[test]
fn a_text_listed_as_written_is_not_read() {
    let repo = Repo::released();
    // Stale by every rule - if it were read.
    repo.write("docs/examples.md", "app 0.0.7 -> 0.0.8, tagged v0.0.7\n");
    repo.write(
        "release.toml",
        &RELEASE.replace(
            r#"as_written = ["docs/adr/"]"#,
            r#"as_written = ["docs/adr/", "docs/examples.md"]"#,
        ),
    );
    repo.commit("docs: examples", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);
    assert!(plan.ready, "{:#?}", plan.checks);
}

#[test]
fn an_old_dependency_update_stops_the_release() {
    let repo = Repo::released();
    let plan = Release::open(repo.path())
        .unwrap()
        .plan(&Sources {
            registries: Some(&Held::released()),
            record: None,
            now: UNIX_EPOCH + Duration::from_secs(NOW + 7 * DAY),
        })
        .unwrap();
    assert_eq!(failing(&plan), ["stack"], "{:#?}", plan.checks);
    assert!(find(&plan, "stack").summary.contains("8 days"));
}

#[test]
fn manifests_that_disagree_stop_the_release() {
    let repo = Repo::released();
    repo.write(
        "npm/package.json",
        &NPM.replace("\"version\": \"0.2.0\"", "\"version\": \"0.1.9\""),
    );
    repo.commit("fix: forget the wrapper", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(failing(&plan), ["manifests"], "{:#?}", plan.checks);
    assert!(
        plan.steps.bump.iter().all(|e| e.at.starts_with("line")),
        "no field is bumped while they disagree"
    );
}

#[test]
fn a_package_that_pins_the_one_beside_it_moves_with_it() {
    let repo = Repo::released();
    repo.write(
        "release.toml",
        &RELEASE.replace(
            "\"npm/package.json\"]",
            "\"npm/package.json\", \"npm/create/package.json\"]",
        ),
    );
    let create = |pin: &str| {
        format!(
            "{{\n  \"name\": \"create-demo\",\n  \"version\": \"0.2.0\",\n  \"dependencies\": {{ \"demo-cli\": \"{pin}\", \"left\": \"0.2.0\" }},\n  \"peerDependencies\": {{ \"demo-cli\": \"^0.2.0\" }}\n}}\n"
        )
    };
    repo.write("npm/create/package.json", &create("0.2.0"));
    repo.commit("feat: begin a project", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(
        status(&plan, "manifests"),
        Status::Pass,
        "{:?}",
        find(&plan, "manifests")
    );
    let moved: Vec<&str> = plan
        .steps
        .bump
        .iter()
        .filter(|edit| edit.path == "npm/create/package.json")
        .map(|edit| edit.at.as_str())
        .collect();
    // Not the package that only happens to be at the same number, and not
    // the range, which says something else.
    assert_eq!(moved, ["version", "dependencies.demo-cli"]);

    // A pin left behind is what the check is for.
    repo.write("npm/create/package.json", &create("0.1.0"));
    repo.commit("fix: pin", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(status(&plan, "manifests"), Status::Fail);
}

#[test]
fn a_wrapper_that_describes_the_product_otherwise_is_caught() {
    let repo = Repo::released();
    repo.write(
        "npm/package.json",
        &NPM.replace("does one thing", "does two things"),
    );
    repo.commit("docs: reword the wrapper", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(failing(&plan), ["descriptions"], "{:#?}", plan.checks);
}

#[test]
fn a_second_readme_and_a_relative_link_are_caught() {
    let repo = Repo::released();
    repo.write("npm/README.md", "# demo\n");
    repo.write(
        "README.md",
        &format!("{README}\n![logo](assets/logo.svg)\n"),
    );
    repo.commit("docs: a second readme", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(failing(&plan), ["readme"], "{:#?}", plan.checks);
    let readme = find(&plan, "readme");
    assert_eq!(readme.details.len(), 2, "{readme:?}");
}

#[test]
fn nothing_since_the_tag_is_nothing_to_release() {
    let repo = Repo::empty();
    repo.write("Cargo.toml", CARGO);
    repo.write("npm/package.json", NPM);
    repo.write("README.md", README);
    repo.write("CHANGELOG.md", "# Changelog\n\n## [0.2.0] - 2026-09-01\n");
    repo.write(".github/workflows/ci.yml", "name: CI\n");
    repo.write(".github/workflows/publish.yml", PUBLISH);
    repo.write("docs/adr/0001-a.md", "x\n");
    repo.write("release.toml", RELEASE);
    repo.commit("chore(deps): update", NOW - DAY);
    repo.git(&["tag", "v0.2.0"], NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    assert!(failing(&plan).contains(&"commits"), "{:#?}", plan.checks);
    assert!(failing(&plan).contains(&"number"), "{:#?}", plan.checks);
}

/// The files of a project, committed once as `subject`, `age` seconds ago.
fn born(subject: &str, age: u64) -> Repo {
    let repo = Repo::empty();
    for (path, text) in [
        ("Cargo.toml", CARGO),
        ("npm/package.json", NPM),
        ("README.md", README),
        ("CHANGELOG.md", "# Changelog\n"),
        (".github/workflows/ci.yml", "name: CI\n"),
        (".github/workflows/publish.yml", PUBLISH),
        ("docs/adr/0001-a.md", "x\n"),
        ("release.toml", RELEASE),
    ] {
        repo.write(path, text);
    }
    repo.commit(subject, NOW - age);
    repo
}

/// What the CLI prints and the window shows is one list, in the order a run goes.
#[test]
fn the_plan_says_what_a_run_would_do_step_by_step() {
    let repo = Repo::released();
    repo.commit("feat: add a command", NOW);
    let plan = repo.plan(&Held::released(), None);
    let mut steps: Vec<&str> = plan.would.iter().map(|would| would.step).collect();
    steps.dedup();
    let order: Vec<usize> = steps
        .iter()
        .map(|step| {
            furca_release::STEPS
                .iter()
                .position(|each| each == step)
                .expect("a step of the run")
        })
        .collect();
    assert!(order.is_sorted(), "{steps:?}");
    for step in ["bump", "changelog", "gate", "commit", "ci", "tag"] {
        assert!(steps.contains(&step), "{step} in {steps:?}");
    }
    let gate: Vec<&str> = plan
        .would
        .iter()
        .filter(|would| would.step == "gate")
        .map(|would| would.what.as_str())
        .collect();
    let commands: Vec<&str> = plan.steps.gate.iter().map(String::as_str).collect();
    assert_eq!(gate, commands);
}

/// A new project is born on the stack of its day: a week of no `chore(deps)`
/// is not yet a stack nobody updated.
#[test]
fn a_project_days_old_has_the_stack_it_began_with() {
    let young = born("feat: scaffold the project with lyrn", 6 * DAY);
    let plan = young.plan(&Held::released(), None);
    let check = find(&plan, "stack");
    assert_eq!(check.status, Status::Pass, "{check:?}");
    assert!(check.summary.contains("6 days ago"), "{check:?}");
    assert!(check.details[0].ends_with("feat: scaffold the project with lyrn"));

    let old = born("feat: scaffold the project with lyrn", 7 * DAY);
    old.write("README.md", &README.replace("demo", "demo "));
    old.commit("feat: yesterday", NOW - DAY);
    let plan = old.plan(&Held::released(), None);
    let check = find(&plan, "stack");
    assert_eq!(check.status, Status::Fail, "{check:?}");
    assert!(check.summary.contains("never been updated"), "{check:?}");
}

/// A first commit stands in only while there is no update: an update that went
/// stale is stale however young the project.
#[test]
fn an_update_is_what_counts_once_there_is_one() {
    let repo = born("chore(deps): update", 8 * DAY);
    let plan = repo.plan(&Held::released(), None);
    let check = find(&plan, "stack");
    assert_eq!(check.status, Status::Fail, "{check:?}");
    assert!(check.summary.contains("8 days"), "{check:?}");
}

#[test]
fn a_changelog_section_is_read_as_the_line_writes_it() {
    let repo = Repo::released();
    repo.write(
        "CHANGELOG.md",
        "# Changelog\n\n## 🎉 [0.2.0] - 2026-09-01\n",
    );
    repo.commit("docs: dress the changelog", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    let check = find(&plan, "changelog");
    assert_eq!(check.status, Status::Pass, "{check:?}");
    assert!(!check.summary.contains("no section"), "{check:?}");
}

#[test]
fn a_first_release_takes_the_number_the_manifests_carry() {
    let repo = Repo::empty();
    for (path, text) in [
        ("Cargo.toml", CARGO.replace("0.2.0", "0.1.0")),
        ("npm/package.json", NPM.replace("0.2.0", "0.1.0")),
        ("README.md", README.replace("0.2.0", "0.1.0")),
        ("CHANGELOG.md", "# Changelog\n".to_owned()),
        (".github/workflows/ci.yml", "name: CI\n".to_owned()),
        (".github/workflows/publish.yml", PUBLISH.to_owned()),
        ("docs/adr/0001-a.md", "x\n".to_owned()),
        ("release.toml", RELEASE.to_owned()),
    ] {
        repo.write(path, &text);
    }
    repo.commit("chore(deps): pin the toolchain", NOW - DAY);
    repo.commit("feat: the first command", NOW - DAY);
    let held = Held {
        crates: Ok(None),
        npm: Ok(None),
        asked: RefCell::new(0),
    };
    let plan = repo.plan(&held, None);
    assert!(plan.ready, "{:#?}", plan.checks);
    let proposed = plan.proposed.expect("a proposal");
    assert_eq!(
        (proposed.version, proposed.source, proposed.bump),
        (Version::new(0, 1, 0), Origin::Manifests, None)
    );
    assert!(plan.steps.bump.is_empty(), "the files already say 0.1.0");
}

#[test]
fn a_workspace_brings_its_members_and_their_path_dependencies() {
    let repo = Repo::released();
    repo.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"0.2.0\"\ndescription = \"A demo that does one thing.\"\nreadme = \"README.md\"\n",
    );
    repo.write(
        "crates/demo/Cargo.toml",
        "[package]\nname = \"demo\"\nversion.workspace = true\ndescription.workspace = true\nreadme.workspace = true\n\n[dependencies]\ndemo-core = { path = \"../demo-core\", version = \"0.1.0\" }\nserde = { version = \"1.0.0\" }\n",
    );
    repo.write(
        "crates/demo-core/Cargo.toml",
        "[package]\nname = \"demo-core\"\nversion.workspace = true\n",
    );
    repo.write(
        "release.toml",
        &RELEASE.replace(
            "manifest = \"Cargo.toml\"",
            "manifest = \"crates/demo/Cargo.toml\"",
        ),
    );
    repo.commit("refactor!: split the crate", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);

    assert_eq!(failing(&plan), ["manifests"], "{:#?}", plan.checks);
    let manifests = find(&plan, "manifests");
    assert!(
        manifests
            .details
            .iter()
            .any(|d| d.contains("crates/demo/Cargo.toml `dependencies.demo-core.version` = 0.1.0")),
        "{manifests:?}"
    );
    assert!(
        !manifests.details.iter().any(|d| d.contains("serde")),
        "a registry dependency is someone else's number: {manifests:?}"
    );

    repo.write(
        "crates/demo/Cargo.toml",
        "[package]\nname = \"demo\"\nversion.workspace = true\ndescription.workspace = true\nreadme.workspace = true\n\n[dependencies]\ndemo-core = { path = \"../demo-core\", version = \"0.2.0\" }\n",
    );
    // The lockfile keeps an entry per member; a crate from the registry
    // carries someone else's number.
    repo.write(
        "Cargo.lock",
        "version = 4

[[package]]
name = \"demo\"
version = \"0.2.0\"

[[package]]
name = \"demo-core\"
version = \"0.2.0\"

[[package]]
name = \"serde\"
version = \"0.2.0\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
",
    );
    repo.commit("fix: name the member's version", NOW - DAY + 120);
    let plan = repo.plan(&Held::released(), None);
    assert!(plan.ready, "{:#?}", plan.checks);
    let locked: Vec<&str> = plan
        .steps
        .bump
        .iter()
        .filter(|e| e.path == "Cargo.lock")
        .map(|e| e.at.as_str())
        .collect();
    assert_eq!(
        locked,
        ["package.demo.version", "package.demo-core.version"]
    );
    // Breaking before 1.0 is a minor step.
    assert_eq!(
        plan.proposed.as_ref().map(|p| p.version.clone()),
        Some(Version::new(0, 3, 0))
    );
    assert!(
        plan.steps
            .bump
            .iter()
            .any(|e| e.path == "crates/demo/Cargo.toml" && e.at == "dependencies.demo-core.version"),
        "{:#?}",
        plan.steps.bump
    );
}

#[test]
fn every_problem_in_release_toml_is_reported_at_once() {
    let repo = Repo::released();
    repo.write(
        "release.toml",
        &RELEASE
            .replace("changelog = \"CHANGELOG.md\"", "changelog = \"CHANGES.md\"")
            .replace("workflow = \"ci.yml\"", "workflow = \"build.yml\"")
            .replace("wraps = \"demo\"", "wraps = \"nobody\""),
    );
    let error = match Release::open(repo.path()) {
        Err(Error::Config(problems)) => problems,
        other => panic!("expected a config error, got {:?}", other.map(|_| ())),
    };
    assert_eq!(error.len(), 3, "{error:#?}");
}

#[test]
fn an_unknown_key_in_release_toml_is_refused() {
    let repo = Repo::released();
    repo.write("release.toml", &format!("{RELEASE}\n[extra]\nkey = 1\n"));
    assert!(matches!(Release::open(repo.path()), Err(Error::Config(_))));
}

#[test]
fn a_repository_without_release_toml_says_so() {
    let repo = Repo::empty();
    repo.commit("chore: found", NOW);
    match Release::open(repo.path()) {
        Err(Error::NoConfig(path)) => assert_eq!(canonical(&path), canonical(repo.path())),
        other => panic!("expected NoConfig, got {:?}", other.map(|_| ())),
    }
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).expect("canonical")
}

#[test]
fn the_plan_serializes_to_the_documented_shape() {
    let repo = Repo::released();
    let plan = repo.plan(&Held::released(), Some(&Aimed("0.3.0")));
    let json = serde_json::to_value(&plan).expect("serializes");
    assert_eq!(json["project"], "demo");
    assert_eq!(json["released"], "0.2.0");
    assert_eq!(json["proposed"]["version"], "0.3.0");
    assert_eq!(json["proposed"]["source"], "record");
    assert_eq!(json["proposed"]["bump"], "minor");
    assert_eq!(json["stage"]["title"], "Demo stage");
    assert_eq!(json["checks"][0]["name"], "number");
    assert_eq!(json["checks"][0]["status"], "pass");
    assert_eq!(json["steps"]["ci"]["provider"], "github");
    assert!(
        json["steps"]["post"]["deploy"].is_object(),
        "{}",
        json["steps"]["post"]
    );
    assert!(json["steps"]["post"]["install"].is_null());
    assert_eq!(json["steps"]["publish"][1]["registry"], "npm");
    assert_eq!(json["ready"], true);
}

#[test]
fn a_wrapper_may_share_its_crates_name() {
    let repo = Repo::released();
    repo.write("npm/package.json", &NPM.replace("demo-cli", "demo"));
    repo.write(
        "release.toml",
        &RELEASE.replace("name = \"demo-cli\"", "name = \"demo\""),
    );
    repo.commit(
        "build: publish the wrapper under the crate's name",
        NOW - DAY + 60,
    );
    let plan = repo.plan(&Held::released(), None);
    assert!(plan.ready, "{:#?}", plan.checks);
    assert_eq!(
        find(&plan, "descriptions").summary,
        "the wrapper says what it wraps says"
    );
}

#[test]
fn an_example_app_may_keep_its_own_readme() {
    let repo = Repo::released();
    repo.write(
        "examples/web/package.json",
        "{ \"name\": \"web-example\" }\n",
    );
    repo.write("examples/web/README.md", "# Run the example\n");
    repo.commit("docs: an example app", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(status(&plan, "readme"), Status::Pass, "{:#?}", plan.checks);
}

#[test]
fn after_one_a_breaking_fix_is_a_major_step() {
    let repo = Repo::released();
    for (path, text) in [
        ("Cargo.toml", CARGO.replace("0.2.0", "1.4.0")),
        ("npm/package.json", NPM.replace("0.2.0", "1.4.0")),
        ("README.md", README.replace("0.2.0", "1.4.0")),
        (
            "CHANGELOG.md",
            "# Changelog\n\n## [1.4.0] - 2026-09-20\n".to_owned(),
        ),
    ] {
        repo.write(path, &text);
    }
    repo.commit("chore(release): v1.4.0", NOW - DAY + 60);
    repo.git(&["tag", "-a", "v1.4.0", "-m", "v1.4.0"], NOW - DAY + 60);
    repo.commit(
        "fix: drop the old flag\n\nBREAKING CHANGE: --old is gone",
        NOW - DAY + 120,
    );
    let held = Held {
        crates: Ok(Some(vec!["1.4.0"])),
        npm: Ok(Some(vec!["1.4.0"])),
        asked: RefCell::new(0),
    };
    let plan = repo.plan(&held, None);
    assert!(plan.ready, "{:#?}", plan.checks);
    assert_eq!(plan.tally.breaking, 1);
    assert_eq!(
        plan.proposed.map(|p| p.version),
        Some(Version::new(2, 0, 0))
    );
}

#[test]
fn a_section_for_the_new_number_is_a_duplicate_until_the_manifests_carry_it() {
    let repo = Repo::released();
    repo.write(
        "CHANGELOG.md",
        "# Changelog

## [0.3.0] - 2026-10-01

## [0.2.0] - 2026-09-01
",
    );
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(failing(&plan), ["changelog"], "{:#?}", plan.checks);

    // The release edits made: the number in the manifests and the texts.
    repo.write("Cargo.toml", &CARGO.replace("0.2.0", "0.3.0"));
    repo.write("npm/package.json", &NPM.replace("0.2.0", "0.3.0"));
    repo.write("README.md", &README.replace("0.2.0", "0.3.0"));
    let plan = repo.plan(&Held::released(), None);
    assert!(plan.ready, "{:#?}", plan.checks);
    assert!(plan.steps.bump.is_empty(), "{:#?}", plan.steps.bump);
}

#[test]
fn a_version_in_a_table_row_is_said_before_the_bump_rewrites_it() {
    let repo = Repo::released();
    repo.write(
        "docs/commands.md",
        "| Command | Since |
| --- | --- |
| `pulse` | v0.2.0 |
",
    );
    repo.commit("docs: list the commands", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);

    assert!(plan.ready, "a warning does not stop it: {:#?}", plan.checks);
    let texts = find(&plan, "texts");
    assert_eq!(texts.status, Status::Warn, "{texts:?}");
    assert!(
        texts
            .details
            .iter()
            .any(|d| d.contains("docs/commands.md:3: v0.2.0")
                && d.contains("historical-versions block")),
        "{texts:?}"
    );
    assert!(
        plan.steps
            .bump
            .iter()
            .any(|e| e.path == "docs/commands.md" && e.at == "line 3"),
        "it is still bumped: {:#?}",
        plan.steps.bump
    );
}

#[test]
fn a_held_tag_trigger_is_put_back_by_the_bump() {
    let repo = Repo::released();
    let held = "name: Publish\n\n# The tag trigger waits for the first publish.\non:\n  workflow_dispatch:\n    inputs:\n      tag:\n        required: true\n";
    repo.write(".github/workflows/publish.yml", held);
    repo.commit("ci: hold the publish tag trigger", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);

    assert!(plan.ready, "{:#?}", plan.checks);
    let trigger = find(&plan, "trigger");
    assert_eq!(trigger.status, Status::Warn, "{trigger:#?}");
    assert!(
        trigger.summary.contains("puts `push: tags: ['v*']` back"),
        "{trigger:#?}"
    );
    let edit = plan
        .steps
        .bump
        .iter()
        .find(|e| e.path == ".github/workflows/publish.yml")
        .expect("the bump puts the trigger back");
    assert_eq!(edit.from, "workflow_dispatch");
    assert_eq!(edit.at, "on");
}

#[test]
fn a_tag_trigger_that_leaves_the_tag_out_stops_the_release() {
    let repo = Repo::released();
    for (workflow, summary) in [
        (
            "on:\n  push:\n    tags: ['release-*']\n",
            "its filter leaves v0.3.0 out",
        ),
        ("on:\n  push:\n    branches: [main]\n", "never on a tag"),
        ("name: Publish\n", "cannot be read"),
    ] {
        repo.write(".github/workflows/publish.yml", workflow);
        repo.commit("ci: change the publish trigger", NOW - DAY);
        let plan = repo.plan(&Held::released(), None);
        let trigger = find(&plan, "trigger");
        assert_eq!(trigger.status, Status::Fail, "{workflow}: {trigger:#?}");
        assert!(
            trigger.summary.contains(summary),
            "{workflow}: {trigger:#?}"
        );
        assert!(
            !plan
                .steps
                .bump
                .iter()
                .any(|e| e.path == ".github/workflows/publish.yml"),
            "nothing is rewritten"
        );
    }
}

#[test]
fn an_installer_that_asks_for_a_target_the_release_lacks_is_caught() {
    let repo = Repo::released();
    let ps1 = "$name = \"demo-$tag-x86_64-pc-windows-msvc\"\n";
    let sh = "TARGET=\"aarch64-apple-darwin\"\nLIBC=\"$ARCH-unknown-linux-musl\"\n";
    repo.write("tools/install.ps1", ps1);
    repo.write("tools/install.sh", sh);
    repo.write(
        "release.toml",
        &format!(
            "{RELEASE}\n[page]\nassets = [\"demo-{{tag}}-x86_64-pc-windows-msvc.zip\", \"demo-{{tag}}-aarch64-apple-darwin.tar.gz\", \"demo-{{tag}}-x86_64-unknown-linux-gnu.tar.gz\"]\n"
        ),
    );
    repo.commit("build: add the installers", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    let installers = find(&plan, "installers");
    assert_eq!(installers.status, Status::Fail, "{installers:#?}");
    assert_eq!(
        installers.details,
        [
            "tools/install.sh asks for -unknown-linux-musl, and no file of `[page] assets` is built for it"
        ]
    );

    repo.write(
        "tools/install.sh",
        "TARGET=\"aarch64-apple-darwin\"\nLIBC=\"$ARCH-unknown-linux-gnu\"\n",
    );
    repo.commit("fix: ask for the archive the release builds", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    let installers = find(&plan, "installers");
    assert_eq!(installers.status, Status::Pass, "{installers:#?}");
    assert_eq!(
        installers.summary,
        "2 installers ask for 3 targets the release page carries"
    );
}

/// A desktop release's installer names no target, and its files do not either:
/// the table says what the plan could not read.
#[test]
fn a_table_of_files_stands_in_for_the_targets_an_installer_does_not_name() {
    let repo = Repo::released();
    repo.write("tools/install.ps1", "# installs the app\n");
    repo.write("tools/install.sh", "# installs the app\n");
    let page =
        "\n[page]\nassets = [\"demo_{version}_app\", \"demo-{tag}.zip\"]\n\n[post.install]\n";
    repo.write("release.toml", &format!("{RELEASE}{page}"));
    repo.commit("build: add the installers", NOW - DAY);

    let plan = repo.plan(&Held::released(), None);
    let blind = find(&plan, "installers");
    assert_eq!(blind.status, Status::Warn, "{blind:#?}");

    let table = "\n[post.install.files]\nx86_64-unknown-linux-gnu = \"demo_{version}_app\"\nx86_64-pc-windows-msvc = \"demo-{tag}.zip\"\n";
    repo.write("release.toml", &format!("{RELEASE}{page}{table}"));
    repo.commit("build: name the file", NOW - DAY);

    let plan = repo.plan(&Held::released(), None);
    let named = find(&plan, "installers");
    assert_eq!(named.status, Status::Pass, "{named:#?}");
    assert_eq!(
        named.summary,
        "2 installers ask for 2 targets the release page carries"
    );
}

/// The table is held to the file's own list, and its keys to being targets: a
/// misspelt one would simply never be asked for.
#[test]
fn a_table_of_files_that_says_what_cannot_be_is_refused() {
    let repo = Repo::released();
    repo.write("tools/install.ps1", "# installs the app\n");
    repo.write("tools/install.sh", "# installs the app\n");
    repo.write(
        "release.toml",
        &format!(
            "{RELEASE}\n[page]\nassets = [\"demo_{{version}}_app\"]\n\n[post.install]\n\n[post.install.files]\nx86_64-linux = \"demo_{{version}}_app\"\naarch64-apple-darwin = \"demo_{{version}}.tar.gz\"\n"
        ),
    );
    let problems = match Release::open(repo.path()) {
        Err(Error::Config(problems)) => problems,
        other => panic!("not refused: {:?}", other.err()),
    };
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(problems.iter().any(|p| p.contains("`x86_64-linux`")));
    assert!(
        problems
            .iter()
            .any(|p| p.contains("not one of `page.assets`"))
    );
}

#[test]
fn an_install_without_its_installers_or_with_a_bad_asset_is_refused() {
    let repo = Repo::released();
    repo.write(
        "release.toml",
        &RELEASE.replace(
            "[post.deploy]\n",
            "[post.install]\naliases = [\"demo\"]\n\n[page]\nassets = [\"demo-{target}.zip\"]\n",
        ),
    );
    let problems = match Release::open(repo.path()) {
        Err(Error::Config(problems)) => problems,
        other => panic!("expected a config error, got {:?}", other.map(|_| ())),
    };
    assert_eq!(problems.len(), 4, "{problems:#?}");
    assert!(problems.iter().any(|p| p.contains("tools/install.ps1")));
    assert!(problems.iter().any(|p| p.contains("tools/install.sh")));
    assert!(problems.iter().any(|p| p.contains("aliases")));
    assert!(problems.iter().any(|p| p.contains("placeholder")));
}

/// The convention has no one type for an update, and a tool writes `build`.
#[test]
fn an_update_of_the_stack_may_be_a_build_commit() {
    let repo = Repo::released();
    let a_week_on = Sources {
        registries: Some(&Held::released()),
        record: None,
        now: UNIX_EPOCH + Duration::from_secs(NOW + 7 * DAY),
    };
    let stack = || {
        let plan = Release::open(repo.path())
            .expect("the repository opens")
            .plan(&a_week_on)
            .expect("a plan");
        find(&plan, "stack").clone()
    };
    repo.commit("fix(deps): pin one crate", NOW + 6 * DAY);
    assert_eq!(stack().status, Status::Fail, "one crate is not the stack");

    repo.commit("build(deps): update the stack", NOW + 6 * DAY);
    let check = stack();
    assert_eq!(check.status, Status::Pass, "{check:?}");
    assert_eq!(check.summary, "updated yesterday");
}

/// What moved the stack is said by the lockfiles, and not by the words of the
/// commit: the update that clears an audit is a fix, and one crate patched
/// moves the few that hang on it.
#[test]
fn an_update_of_the_stack_is_told_by_the_lockfiles() {
    let lock = |moved: usize| {
        let packages: String = (0..20)
            .map(|n| {
                let patch = usize::from(n < moved);
                format!(
                    "\n[[package]]\nname = \"dep-{n}\"\nversion = \"1.0.{patch}\"\nsource = \"registry+https://example.com/index\"\n"
                )
            })
            .collect();
        format!("version = 4\n{packages}")
    };
    let stack = |moved: &[(usize, &str, u64)]| {
        let repo = Repo::released();
        repo.write("tools/Cargo.lock", &lock(0));
        repo.commit("feat: add a tool", NOW);
        for (count, message, day) in moved {
            repo.write("tools/Cargo.lock", &lock(*count));
            repo.commit(message, NOW + day * DAY);
        }
        let plan = Release::open(repo.path())
            .expect("the repository opens")
            .plan(&Sources {
                registries: Some(&Held::released()),
                record: None,
                now: UNIX_EPOCH + Duration::from_secs(NOW + 9 * DAY),
            })
            .expect("a plan");
        find(&plan, "stack").clone()
    };
    let check = stack(&[(9, "fix(deps): take the patched tls", 8)]);
    assert_eq!(check.status, Status::Fail, "{check:?}");
    assert!(check.summary.contains("10 days"), "{check:?}");

    let check = stack(&[
        (10, "fix(deps): clear the audit", 7),
        (11, "fix: keep the order", 8),
    ]);
    assert_eq!(check.status, Status::Pass, "{check:?}");
    assert_eq!(check.summary, "updated 2 days ago");
    assert!(
        check.details[0].contains("fix(deps): clear the audit")
            && check.details[0].ends_with(", 10 packages moved"),
        "{check:?}"
    );

    // Ten that moved a week ago are as stale as any other update.
    let check = stack(&[(20, "build: take the rest of the latest", 2)]);
    assert_eq!(check.status, Status::Fail, "{check:?}");
    assert!(check.summary.contains("7 days"), "{check:?}");
}

/// A crate with a life of its own in the product's workspace: its number is
/// neither compared nor moved, nor is a dependency on it, nor its entry in
/// the lockfile.
#[test]
fn a_member_with_a_version_of_its_own_keeps_it() {
    let repo = Repo::released();
    repo.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"0.2.0\"\ndescription = \"A demo that does one thing.\"\nreadme = \"README.md\"\n\n[workspace.dependencies]\ndemo-seal = { path = \"crates/demo-seal\", version = \"0.1.1\" }\n",
    );
    repo.write(
        "crates/demo/Cargo.toml",
        "[package]\nname = \"demo\"\nversion.workspace = true\ndescription.workspace = true\nreadme.workspace = true\n\n[dependencies]\ndemo-seal = { path = \"../demo-seal\", version = \"0.1.1\" }\n",
    );
    repo.write(
        "crates/demo-seal/Cargo.toml",
        "[package]\nname = \"demo-seal\"\nversion = \"0.1.1\"\n",
    );
    repo.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"0.2.0\"\n\n[[package]]\nname = \"demo-seal\"\nversion = \"0.1.1\"\n",
    );
    let toml = RELEASE.replace(
        "manifest = \"Cargo.toml\"",
        "manifest = \"crates/demo/Cargo.toml\"",
    );
    repo.write("release.toml", &toml);
    repo.commit("refactor: split the crate", NOW - DAY + 60);

    let plan = repo.plan(&Held::released(), None);
    assert!(plan.ready, "{:#?}", plan.checks);
    let manifests = find(&plan, "manifests");
    assert_eq!(
        manifests.details,
        ["crates/demo-seal/Cargo.toml keeps a version of its own, 0.1.1: the release leaves it"]
    );
    assert!(
        plan.steps
            .bump
            .iter()
            .all(|e| !e.path.contains("seal") && !e.at.contains("seal")),
        "{:#?}",
        plan.steps.bump
    );
    assert!(
        plan.steps
            .bump
            .iter()
            .any(|e| e.at == "package.demo.version"),
        "{:#?}",
        plan.steps.bump
    );

    // Published with the product, it is the product's number after all.
    repo.write(
        "release.toml",
        &format!(
            "{toml}\n[[package]]\nregistry = \"crates\"\nname = \"demo-seal\"\nmanifest = \"crates/demo-seal/Cargo.toml\"\n"
        ),
    );
    repo.commit("build: publish the seal", NOW - DAY + 120);
    let plan = repo.plan(&Held::released(), None);
    let manifests = find(&plan, "manifests");
    assert_eq!(manifests.status, Status::Fail, "{manifests:#?}");
    assert!(manifests.summary.contains("0.1.1, 0.2.0"), "{manifests:#?}");
}

/// The root is a package itself, so its members write their versions out, and
/// one that differs was forgotten - unless nobody outside can take it.
#[test]
fn a_member_nobody_can_take_may_count_for_itself() {
    let repo = Repo::released();
    repo.write(
        "Cargo.toml",
        &format!(
            "{CARGO}\n[workspace]\nmembers = [\"crates/bot\"]\n\n[dependencies]\ndemo-bot = {{ path = \"crates/bot\", version = \"0.1.0\" }}\n"
        ),
    );
    let bot = "[package]\nname = \"demo-bot\"\nversion = \"0.1.0\"\npublish = false\n";
    repo.write("crates/bot/Cargo.toml", bot);
    repo.commit("refactor: split the bot off", NOW - DAY + 60);
    let plan = repo.plan(&Held::released(), None);
    let manifests = find(&plan, "manifests");
    assert_eq!(manifests.status, Status::Pass, "{manifests:#?}");
    assert_eq!(
        manifests.details,
        ["crates/bot/Cargo.toml keeps a version of its own, 0.1.0: the release leaves it"]
    );

    repo.write(
        "crates/bot/Cargo.toml",
        &bot.replace("publish = false\n", ""),
    );
    repo.commit("build: let the bot out", NOW - DAY + 120);
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(status(&plan, "manifests"), Status::Fail);
}

/// A product for one system: the installer of the others is not asked for, and
/// one that only says so is not a puzzle.
#[test]
fn an_installer_is_needed_only_for_a_system_the_page_has_files_for() {
    let repo = Repo::released();
    repo.write(
        "tools/install.ps1",
        "$name = \"demo-$tag-x86_64-pc-windows-msvc\"\n",
    );
    let toml = format!(
        "{RELEASE}\n[page]\nassets = [\"demo-{{tag}}-x86_64-pc-windows-msvc.zip\", \"update.txt\"]\n\n[post.install]\n"
    );
    repo.write("release.toml", &toml);
    repo.commit("build: add the installer", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    let installers = find(&plan, "installers");
    assert_eq!(installers.status, Status::Pass, "{installers:#?}");
    assert_eq!(
        installers.summary,
        "1 installer asks for 1 target the release page carries"
    );

    repo.write("tools/install.sh", "echo 'Windows only' >&2\nexit 1\n");
    repo.commit("build: say it is for Windows", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    let installers = find(&plan, "installers");
    assert_eq!(installers.status, Status::Pass, "{installers:#?}");

    // A build for another system, and its installer is missed.
    std::fs::remove_file(repo.path().join("tools/install.sh")).expect("removed");
    repo.write(
        "release.toml",
        &toml.replace("update.txt", "demo-{tag}-aarch64-apple-darwin.tar.gz"),
    );
    match Release::open(repo.path()) {
        Err(Error::Config(problems)) => assert_eq!(
            problems,
            ["the installer `tools/install.sh` does not exist"]
        ),
        other => panic!("not refused: {:?}", other.err()),
    }
}

/// `main` follows a mirror, and the CI is the forge's: the run would commit,
/// push to the mirror and wait for a CI that never comes.
#[test]
fn a_branch_that_follows_a_mirror_of_the_forge_stops_the_release() {
    let repo = Repo::released();
    assert_eq!(
        find(&repo.plan(&Held::released(), None), "remote").status,
        Status::Warn,
        "nowhere to push"
    );

    for (name, url) in [
        ("home", "http://forge.example:8080/ada/demo.git"),
        ("origin", "git@github.com:ada/demo.git"),
    ] {
        repo.git(&["remote", "add", name, url], NOW);
    }
    repo.git(&["config", "branch.main.remote", "home"], NOW);
    repo.git(&["config", "branch.main.merge", "refs/heads/main"], NOW);
    let plan = repo.plan(&Held::released(), None);
    let remote = find(&plan, "remote");
    assert_eq!(remote.status, Status::Fail, "{remote:#?}");
    assert!(!plan.ready);
    assert!(
        remote.details[0].ends_with("`git branch -u origin/main`"),
        "{remote:#?}"
    );

    repo.git(&["config", "branch.main.remote", "origin"], NOW);
    repo.write(
        "release.toml",
        &RELEASE.replace(
            "as_written = [\"docs/adr/\"]",
            "as_written = [\"docs/adr/\"]\nmirrors = [\"home\", \"away\"]",
        ),
    );
    repo.commit("build: name the mirrors", NOW - DAY);
    let plan = repo.plan(&Held::released(), None);
    let remote = find(&plan, "remote");
    assert_eq!(remote.status, Status::Pass, "{remote:#?}");
    assert_eq!(remote.summary, "main follows origin on GitHub");
    assert_eq!(
        remote.details,
        [
            "home gets the branch and the tag once the tag is out",
            "there is no remote away in this clone: nothing goes there"
        ]
    );
    assert_eq!(plan.steps.mirrors, ["home"]);

    // A host of one's own with no github.com beside it may well be GitHub.
    repo.git(&["remote", "remove", "origin"], NOW);
    repo.git(&["config", "branch.main.remote", "home"], NOW);
    repo.git(&["config", "branch.main.merge", "refs/heads/main"], NOW);
    let plan = repo.plan(&Held::released(), None);
    assert_eq!(find(&plan, "remote").status, Status::Pass);
}
