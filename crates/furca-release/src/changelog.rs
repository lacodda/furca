//! The release's section of the changelog, written by `git-cliff-core` from
//! the repository's own `cliff.toml` and put under the changelog's header.
//!
//! Only the new section is rendered. Everything already in the file - the
//! header, the sections of earlier releases, whatever was written there by
//! hand - is kept byte for byte: the line never regenerates a changelog
//! whole, because a regenerated file loses what a person added to it.

use std::collections::BTreeSet;
use std::path::Path;

use furca_core::Repository;
use git_cliff_core::changelog::Changelog;
use git_cliff_core::commit::{Commit, Signature};
use git_cliff_core::config::{CommitParser, Config, GitConfig};
use git_cliff_core::release::Release;

use crate::error::Error;

/// The configuration git-cliff reads at the root of a repository.
pub const CLIFF: &str = "cliff.toml";

/// Renders the section for `tag` from the commits none of the releases `told`
/// has (the tags, the last release of the line first; the whole history for a
/// first release), dated `seconds` after the epoch. Empty when the configuration shows none of the commits.
pub(crate) fn section(
    root: &Path,
    repo: &Repository,
    told: &[&str],
    tag: &str,
    seconds: i64,
) -> Result<String, Error> {
    let mut config = config(root)?;
    // The header is already in the file and stays as it is there.
    config.changelog.header = None;
    config.changelog.footer = None;

    let mut commits = Vec::new();
    let mut types = BTreeSet::new();
    let mut head = None;
    for commit in repo.history_beyond(told)? {
        let commit = commit?;
        head.get_or_insert_with(|| commit.id.clone());
        let message = repo.message(&commit.id)?;
        types.extend(kind(&message).map(str::to_owned));
        let mut cliff = Commit::new(commit.id.clone(), message);
        cliff.author = Signature {
            name: Some(commit.author.name),
            email: Some(commit.author.email),
            timestamp: commit.author.seconds,
        };
        cliff.committer = Signature {
            name: Some(commit.committer.name),
            email: Some(commit.committer.email),
            timestamp: commit.committer.seconds,
        };
        cliff.merge_commit = commit.parents.len() > 1;
        commits.push(cliff);
    }
    // The history comes newest first; git-cliff itself turns it around
    // unless the configuration asks for the newest on top.
    if config.git.sort_commits != "newest" {
        commits.reverse();
    }

    name_groups(&mut config.git, &types)?;

    let release = Release {
        version: Some(tag.to_owned()),
        commits,
        commit_id: head,
        timestamp: Some(seconds),
        previous: Some(Box::new(Release {
            version: told.first().map(|tag| (*tag).to_owned()),
            ..Release::default()
        })),
        repository: Some(root.to_string_lossy().into_owned()),
        ..Release::default()
    };
    let changelog = Changelog::new(vec![release], config, None).map_err(cliff)?;
    let mut out = Vec::new();
    changelog.generate(&mut out).map_err(cliff)?;
    Ok(String::from_utf8_lossy(&out).trim().to_owned())
}

/// The type of a conventional commit, as its author wrote it.
fn kind(message: &str) -> Option<&str> {
    let head = message.split(':').next()?;
    let kind = head.split(['(', '!']).next()?;
    (message.len() > head.len()
        && !kind.is_empty()
        && kind.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    .then_some(kind)
}

/// Gives the commits no parser of the configuration takes a group with a
/// name. git-cliff puts them in one called after the bare type, and the
/// section then reads `### style` among Features and Bug Fixes. The parsers
/// are asked in order, so what the configuration says of a type stands; one
/// that leaves such commits out, or refuses them, is not touched.
fn name_groups(git: &mut GitConfig, types: &BTreeSet<String>) -> Result<(), Error> {
    if !git.conventional_commits || git.filter_commits || git.fail_on_unmatched_commit {
        return Ok(());
    }
    for kind in types {
        let group = match kind.as_str() {
            "feat" => "Features".to_owned(),
            "fix" => "Bug Fixes".to_owned(),
            "perf" => "Performance".to_owned(),
            "refactor" => "Refactoring".to_owned(),
            "docs" => "Documentation".to_owned(),
            "test" => "Testing".to_owned(),
            "ci" => "CI".to_owned(),
            "revert" => "Reverts".to_owned(),
            other => {
                let (first, rest) = other.split_at(1);
                format!("{}{rest}", first.to_ascii_uppercase())
            }
        };
        let parser: CommitParser = serde_json::from_value(serde_json::json!({
            "message": format!(r"^{kind}(\(|!|:)"),
            "group": group,
        }))
        .map_err(|e| Error::Changelog(e.to_string()))?;
        git.commit_parsers.push(parser);
    }
    Ok(())
}

/// The repository's `cliff.toml`, or git-cliff's own default without one.
fn config(root: &Path) -> Result<Config, Error> {
    let path = root.join(CLIFF);
    match std::fs::read_to_string(&path) {
        Ok(text) => text.parse::<Config>().map_err(|e| {
            Error::Config(vec![format!(
                "`{CLIFF}` is not a git-cliff configuration: {e}"
            )])
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            git_cliff_core::embed::EmbeddedConfig::parse().map_err(cliff)
        }
        Err(source) => Err(Error::Read { path, source }),
    }
}

fn cliff(error: git_cliff_core::error::Error) -> Error {
    Error::Changelog(error.to_string())
}

/// `changelog` with `section` put above the first release's section - right
/// under the header - with one blank line on each side. Nothing else in the
/// text moves.
pub(crate) fn insert(changelog: &str, section: &str) -> String {
    let newline = if changelog.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let section = section.replace("\r\n", "\n").replace('\n', newline);
    let mut at = None;
    let mut offset = 0;
    for line in changelog.split_inclusive('\n') {
        if line.starts_with("## ") {
            at = Some(offset);
            break;
        }
        offset += line.len();
    }
    match at {
        Some(at) => format!(
            "{}{section}{newline}{newline}{}",
            &changelog[..at],
            &changelog[at..]
        ),
        None => {
            let head = changelog.trim_end();
            if head.is_empty() {
                format!("{section}{newline}")
            } else {
                format!("{head}{newline}{newline}{section}{newline}")
            }
        }
    }
}

/// The number a line of a changelog heads a section for: `## [1.2.3]`,
/// `## 1.2.3` or `## v1.2.3`, with anything after, and anything before the
/// number - the line's standard `cliff.toml` writes `## 🎉 [1.2.3] - date`.
pub(crate) fn section_number(line: &str) -> Option<&str> {
    let heading = line.strip_prefix("## ")?;
    let start = heading.find(|c: char| c == '[' || c == 'v' || c.is_ascii_digit())?;
    let number = heading[start..]
        .trim_start_matches('[')
        .split([']', ' '])
        .next()?;
    Some(number.trim_start_matches('v'))
}

/// Whether `changelog` has a section for `version`.
pub(crate) fn has_section(changelog: &str, version: &str) -> bool {
    changelog
        .lines()
        .any(|line| section_number(line) == Some(version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_is_found_however_its_heading_is_dressed() {
        for heading in [
            "## [2.15.0] - 2026-10-26",
            "## 2.15.0",
            "## v2.15.0 (2026-10-26)",
            "## 🎉 [2.15.0] - 2026-10-26",
            "## 🎉 v2.15.0",
        ] {
            assert_eq!(section_number(heading), Some("2.15.0"), "{heading}");
            assert!(has_section(&format!("# Log\n\n{heading}\n"), "2.15.0"));
        }
        assert!(!has_section("## 🎉 [2.15.0]\n", "2.15"));
        assert_eq!(section_number("### Features"), None);
        assert_eq!(section_number("## Unreleased"), None);
    }

    #[test]
    fn a_type_is_read_from_a_conventional_header_only() {
        assert_eq!(kind("style: line up"), Some("style"));
        assert_eq!(kind("feat(core)!: walk"), Some("feat"));
        assert_eq!(kind("Merge branch 'next'"), None);
        assert_eq!(kind("a note: see below"), None);
        assert_eq!(kind(": nothing"), None);
        assert_eq!(kind(""), None);
    }

    #[test]
    fn what_the_configuration_leaves_unnamed_gets_a_name() {
        let types: BTreeSet<String> = ["feat", "style", "ci", "wip"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let groups = |config: &str| -> Vec<String> {
            let mut config: Config = config.parse().expect("reads");
            name_groups(&mut config.git, &types).expect("names");
            config
                .git
                .commit_parsers
                .iter()
                .filter_map(|p| p.group.clone())
                .collect()
        };
        assert_eq!(
            groups(
                "[git]\nconventional_commits = true\ncommit_parsers = [{ message = '^feat', group = 'New' }]\n"
            ),
            // The configuration's own word for a type comes first and wins.
            ["New", "CI", "Features", "Style", "Wip"]
        );
        assert_eq!(
            groups(
                "[git]\nconventional_commits = true\nfilter_commits = true\ncommit_parsers = [{ message = '^feat', group = 'New' }]\n"
            ),
            ["New"]
        );
    }

    const OLD: &str =
        "# Changelog\n\nWritten by hand.\n\n## [0.3.0] - 2026-10-05\n\n### Features\n- Plan\n";

    #[test]
    fn the_section_goes_under_the_header_and_nothing_else_moves() {
        let out = insert(OLD, "## [0.4.0] - 2026-10-11\n\n### Features\n- Run");
        assert_eq!(
            out,
            "# Changelog\n\nWritten by hand.\n\n## [0.4.0] - 2026-10-11\n\n### Features\n- Run\n\n## [0.3.0] - 2026-10-05\n\n### Features\n- Plan\n"
        );
        assert!(has_section(&out, "0.4.0") && has_section(&out, "0.3.0"));
        assert!(!has_section(&out, "0.4"));
    }

    #[test]
    fn a_first_section_follows_the_header_and_keeps_its_line_endings() {
        let out = insert("# Changelog\r\n\r\nNotes.\r\n", "## [0.1.0]\n\n- First");
        assert_eq!(
            out,
            "# Changelog\r\n\r\nNotes.\r\n\r\n## [0.1.0]\r\n\r\n- First\r\n"
        );
        assert_eq!(insert("", "## [0.1.0]"), "## [0.1.0]\n");
    }
}
