//! The owner's record of the project: which version the current stage aims
//! at and under what title - and, once a release is out, the word that it
//! went out. The record is rigger's; furca asks it and
//! tells it through its CLI.
//!
//! The record is optional. Without rigger on the machine, or without the
//! project in it, the plan proposes a number from the commits alone and the
//! run writes nothing, and both say so.
//!
//! The record also keeps the list of the owner's projects, which is where
//! `furca line` finds the repositories to read when it is named none, and the
//! task cards `furca start` begins work on (`tasks`).

use std::path::{Path, PathBuf};
use std::process::Command;

use furca_core::Repository;
use semver::Version;
use serde::Serialize;

use crate::install::no_window;

/// The stage the record says is being built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Stage {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub version: Version,
    /// The stage's title, in the record's own language.
    pub title: String,
}

/// What the record says about a project, or why it says nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    Read {
        /// The stage that goes out next: the first one assembled, or the one
        /// being built.
        stage: Stage,
        /// The stages after it that are assembled too. What is built is on the
        /// branch, so they go out in the same release, under its number.
        together: Vec<Stage>,
        /// The version being built beside the stable line, when the record
        /// has one: what early builds lead to.
        milestone: Option<Version>,
    },
    /// Nothing to read, and why: no rigger, an unknown project, a project
    /// recorded at another path.
    Absent(String),
}

/// A release as the run saw it go out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shipped {
    pub tag: String,
    /// A release page went out with its files.
    pub release: bool,
    /// The registries that hold the version, by label: `crates.io`, `npm`.
    pub registries: Vec<String>,
    /// The run installed it for the owner and proved it the release's own build.
    pub installed: bool,
    /// The run deployed it, and the deploy said so.
    pub deployed: bool,
    /// The record's stages that went out in it, first to last, by the numbers
    /// the record gave them - which need not be the release's own.
    pub stages: Vec<Version>,
    /// One line on how it went.
    pub text: String,
}

/// A repository the record keeps, under its project's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Kept {
    pub name: String,
    pub path: PathBuf,
}

/// The record of the project named `name` whose repository is `root`.
pub trait Record {
    fn read(&self, name: &str, root: &Path) -> Reading;

    /// Writes that `shipped` went out, and that its stages went out in it.
    /// Returns what it did to the stages, in lines. `Err` says why nothing was
    /// written: no rigger here, a project the record does not keep at `root`.
    fn shipped(&self, name: &str, root: &Path, shipped: &Shipped) -> Result<Vec<String>, String>;

    /// Writes that a release was given up, in a line of its own. `Err` as in
    /// [`Record::shipped`].
    fn given_up(&self, name: &str, root: &Path, line: &str) -> Result<(), String>;
}

/// The record as rigger keeps it, asked through `rigger ... --json`.
pub struct Rigger;

impl Record for Rigger {
    fn read(&self, name: &str, root: &Path) -> Reading {
        if let Err(why) = self.here(name, root) {
            return Reading::Absent(why);
        }
        let version = match rigger(&["version", "show", name, "--json"]) {
            Ok(version) => version,
            Err(why) => return Reading::Absent(why),
        };
        match stage(&version) {
            Some(stage) => {
                // A rigger without the list names one stage, as it always did.
                let plan = rigger(&["version", "list", name, "--json"]).unwrap_or_default();
                Reading::Read {
                    together: assembled(&plan, &stage),
                    milestone: milestone(&plan),
                    stage,
                }
            }
            None => Reading::Absent(format!(
                "the record's stage for `{name}` names no version furca can read"
            )),
        }
    }

    fn shipped(&self, name: &str, root: &Path, shipped: &Shipped) -> Result<Vec<String>, String> {
        self.here(name, root)?;
        // Before the release is written down: a stage is given a number, or
        // made part of another, while neither of them is out.
        let mut lines = Vec::new();
        for call in regrouping(name, &shipped.tag, &shipped.stages) {
            let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
            lines.push(match rigger(&args) {
                Ok(_) => call.done,
                Err(why) => format!("{why}; by hand: `rigger {}`", call.args.join(" ")),
            });
        }
        let mut args = vec![
            "note",
            name,
            "--kind",
            "shipped",
            "--tag",
            shipped.tag.as_str(),
            "--json",
        ];
        if shipped.release {
            args.push("--release");
        }
        for registry in &shipped.registries {
            args.extend(["--registry", registry.as_str()]);
        }
        if shipped.installed {
            args.push("--installed");
        }
        if shipped.deployed {
            args.push("--deployed");
        }
        if !shipped.text.is_empty() {
            args.push(shipped.text.as_str());
        }
        rigger(&args).map(|_| lines)
    }

    fn given_up(&self, name: &str, root: &Path, line: &str) -> Result<(), String> {
        self.here(name, root)?;
        rigger(&["note", name, "--kind", "change", "--json", line]).map(drop)
    }
}

impl Rigger {
    /// The repositories of the projects the record keeps, in its order.
    /// `Err` says why there is no list: no rigger here, or one that did not
    /// answer.
    pub fn repositories(&self) -> Result<Vec<Kept>, String> {
        kept(&rigger(&["project", "list", "--json"])?)
    }

    fn here(&self, name: &str, root: &Path) -> Result<serde_json::Value, String> {
        let project = rigger(&["project", "show", name, "--json"])?;
        // A project of the same name elsewhere is another project: reading
        // its stage would propose someone else's number, and writing to it
        // would ship someone else's release.
        let recorded = project
            .get("path")
            .and_then(|p| p.as_str())
            .unwrap_or_default();
        if same_place(Path::new(recorded), root) || same_repository(Path::new(recorded), root) {
            Ok(project)
        } else {
            Err(format!(
                "the record keeps `{name}` at another path, not at this repository"
            ))
        }
    }
}

/// One thing rigger is asked to do to a stage, and what to say once it has.
#[derive(Debug, PartialEq, Eq)]
struct Call {
    args: Vec<String>,
    done: String,
}

/// What makes the record's `stages` one release under `tag`: the first takes
/// the tag's number unless one of them has it, and the others become part of
/// it.
fn regrouping(project: &str, tag: &str, stages: &[Version]) -> Vec<Call> {
    let names: Vec<String> = stages.iter().map(crate::version::tag).collect();
    let Some(first) = names.first() else {
        return Vec::new();
    };
    let mut calls = Vec::new();
    let carrier = if names.iter().any(|name| name == tag) {
        tag
    } else {
        let args = ["version", "move", project, first, tag, "--shift", "--json"];
        calls.push(Call {
            args: args.map(str::to_owned).to_vec(),
            done: format!("the record's {first} is {tag} now"),
        });
        first
    };
    let others: Vec<String> = names.iter().filter(|n| *n != carrier).cloned().collect();
    if !others.is_empty() {
        let mut args = vec!["version".to_owned(), "fold".to_owned(), project.to_owned()];
        args.extend(others.iter().cloned());
        args.extend(["--into".to_owned(), tag.to_owned(), "--json".to_owned()]);
        calls.push(Call {
            args,
            done: format!("the record has {} as part of {tag}", others.join(", ")),
        });
    }
    calls
}

/// Reads the stages out of `rigger version list --json` that are assembled and
/// not out, `stage` aside. The milestone built beside the stable line is not
/// one of them, however far it got: it goes out from a branch of its own.
fn assembled(json: &serde_json::Value, stage: &Stage) -> Vec<Stage> {
    waiting(json)
        .filter(|v| is(v, "assembled") && !is(v, "alpha"))
        .filter_map(self::stage)
        .filter(|other| other.version != stage.version)
        .collect()
}

/// Reads the milestone early builds are made of out of the same list.
fn milestone(json: &serde_json::Value) -> Option<Version> {
    waiting(json)
        .filter(|v| is(v, "alpha"))
        .find_map(self::stage)
        .map(|stage| stage.version)
}

/// The versions of the list that are not out.
fn waiting(json: &serde_json::Value) -> impl Iterator<Item = &serde_json::Value> {
    json.get("versions")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter(|v| v.get("shipped_at").is_none_or(serde_json::Value::is_null))
}

fn is(version: &serde_json::Value, key: &str) -> bool {
    version.get(key).and_then(|b| b.as_bool()) == Some(true)
}

/// Reads the stage out of `rigger version show --json`, whose shape rigger
/// documents as a contract.
pub(crate) fn stage(json: &serde_json::Value) -> Option<Stage> {
    let text = |key: &str| json.get(key).and_then(|v| v.as_str()).map(str::to_owned);
    let version = stage_version(&text("version")?)?;
    Some(Stage {
        version,
        title: text("title").unwrap_or_default(),
    })
}

/// Reads the repositories out of `rigger project list --json`. A project
/// that is a folder rather than a repository, one with no path, and one the
/// owner retired are not part of the line's repositories.
pub(crate) fn kept(json: &serde_json::Value) -> Result<Vec<Kept>, String> {
    let projects = json
        .as_array()
        .ok_or("rigger project list printed something other than a list")?;
    Ok(projects
        .iter()
        .filter(|p| p.get("kind").and_then(|k| k.as_str()) == Some("repo"))
        .filter(|p| p.get("retired_at").is_none_or(serde_json::Value::is_null))
        .filter_map(|p| {
            let name = p.get("name")?.as_str()?;
            let path = p.get("path")?.as_str().filter(|path| !path.is_empty())?;
            Some(Kept {
                name: name.to_owned(),
                path: PathBuf::from(path),
            })
        })
        .collect())
}

/// A stage's version as the record spells it: `v0.3.0`, or `v1.15` for a
/// stage titled the short way, which means 1.15.0.
fn stage_version(text: &str) -> Option<Version> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let parts: Vec<&str> = text.split('.').collect();
    let numeric = parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    match parts.len() {
        1 | 2 if numeric => {
            let mut padded = parts.clone();
            padded.resize(3, "0");
            Version::parse(&padded.join(".")).ok()
        }
        _ => Version::parse(text).ok(),
    }
}

pub(crate) fn rigger(args: &[&str]) -> Result<serde_json::Value, String> {
    let mut command = Command::new("rigger");
    command.args(args);
    no_window(&mut command);
    let output = match command.output() {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("rigger is not installed here".to_owned());
        }
        Err(error) => return Err(format!("rigger did not start: {error}")),
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let why = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("no reason given");
        return Err(format!("rigger {}: {}", args[..2].join(" "), why.trim()));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| {
        format!(
            "rigger {} printed what is not JSON: {e}",
            args[..2].join(" ")
        )
    })
}

/// Whether two paths name the same directory, compared after the file
/// system resolves them - never as text, which differs in case and
/// separators on Windows.
pub(crate) fn same_place(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Whether two directories are worktrees of one repository: the branch of
/// early builds is mostly checked out beside the other, and is the same
/// project.
fn same_repository(a: &Path, b: &Path) -> bool {
    match (Repository::open(a), Repository::open(b)) {
        (Ok(a), Ok(b)) => same_place(a.common_dir(), b.common_dir()),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stage_is_read_from_the_documented_shape() {
        let json = serde_json::json!({
            "project": "furca",
            "version": "v0.3.0",
            "title": "Release engine: plan",
            "status": "planned",
            "tasks": []
        });
        let read = stage(&json).expect("a stage");
        assert_eq!(read.version, Version::new(0, 3, 0));
        assert_eq!(read.title, "Release engine: plan");

        let short = serde_json::json!({ "version": "v1.15", "title": "x" });
        assert_eq!(
            stage(&short).expect("a stage").version,
            Version::new(1, 15, 0)
        );
        assert_eq!(stage_version("v2"), Some(Version::new(2, 0, 0)));
        assert_eq!(
            stage_version("v1.0.0-rc.1"),
            Version::parse("1.0.0-rc.1").ok()
        );
        assert_eq!(stage_version("v1..2"), None);

        assert_eq!(stage(&serde_json::json!({ "version": "next" })), None);
    }

    #[test]
    fn stages_with_nothing_left_but_a_release_go_out_together() {
        let first = Stage {
            version: Version::new(0, 6, 0),
            title: "Search".to_owned(),
        };
        let version = |number: &str, assembled: bool, alpha: bool, shipped: Option<&str>| {
            serde_json::json!({
                "version": number, "title": "x", "assembled": assembled,
                "alpha": alpha, "shipped_at": shipped,
            })
        };
        let plan = serde_json::json!({ "versions": [
            version("v0.5.0", true, false, Some("2026-10-01")),
            version("v0.6.0", true, false, None),
            version("v0.7.0", true, false, None),
            version("v0.8.0", false, false, None),
            version("v1.0.0", true, true, None),
        ]});
        let together: Vec<Version> = assembled(&plan, &first)
            .into_iter()
            .map(|s| s.version)
            .collect();
        assert_eq!(together, [Version::new(0, 7, 0)]);
        assert_eq!(milestone(&plan), Some(Version::new(1, 0, 0)));
        // A rigger that has no such list.
        assert!(assembled(&serde_json::Value::Null, &first).is_empty());
        assert_eq!(milestone(&serde_json::Value::Null), None);
    }

    #[test]
    fn the_record_is_told_what_number_its_stages_went_out_under() {
        let calls = |tag: &str, stages: &[(u64, u64, u64)]| -> Vec<String> {
            let stages: Vec<Version> = stages
                .iter()
                .map(|(a, b, c)| Version::new(*a, *b, *c))
                .collect();
            regrouping("demo", tag, &stages)
                .iter()
                .map(|call| call.args.join(" "))
                .collect()
        };
        assert!(calls("v0.6.0", &[]).is_empty(), "a patch between stages");
        assert!(calls("v0.6.0", &[(0, 6, 0)]).is_empty());
        assert_eq!(
            calls("v0.6.0", &[(0, 6, 0), (0, 7, 0), (0, 8, 0)]),
            ["version fold demo v0.7.0 v0.8.0 --into v0.6.0 --json"]
        );
        assert_eq!(
            calls("v0.6.0", &[(0, 7, 0), (0, 8, 0)]),
            [
                "version move demo v0.7.0 v0.6.0 --shift --json",
                "version fold demo v0.8.0 --into v0.6.0 --json"
            ]
        );
    }

    #[test]
    fn the_line_is_the_repositories_the_record_keeps_and_has_not_retired() {
        let json = serde_json::json!([
            { "name": "app", "path": "/src/app", "kind": "repo", "retired_at": null },
            { "name": "old", "path": "/src/old", "kind": "repo", "retired_at": "2026-10-13T17:41:26Z" },
            { "name": "notes", "path": "/notes", "kind": "folder", "retired_at": null },
            { "name": "place", "path": null, "kind": "repo", "retired_at": null },
            { "name": "lib", "path": "/src/lib", "kind": "repo" }
        ]);
        let kept = kept(&json).expect("a list");
        let names: Vec<&str> = kept.iter().map(|k| k.name.as_str()).collect();
        assert_eq!(names, ["app", "lib"]);
        assert_eq!(kept[0].path, PathBuf::from("/src/app"));

        assert!(super::kept(&serde_json::json!({ "error": "x" })).is_err());
    }
}
