//! What an installed product reads of a release: which version it is, what it
//! brings, and where the bundle for each system is, with its signature.
//!
//! The file is [`FEED`], on the page of every release, in the shape Tauri's
//! updater reads. Its latest stable one has an address that never changes,
//! `<repository>/releases/latest/download/latest.json`, and the list of channels
//! leads to the one of an early build. It is made where the bundles are, once
//! they are signed, and refused unless every bundle is there and its signature
//! is one the product will take: a feed nobody can use is found out by everybody
//! who has the product, and by nobody before them (ADR 0033).

use std::collections::BTreeMap;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::changelog::section_number;
use crate::config::Updates;
use crate::error::Error;
use crate::hosting::Forge;
use crate::plan::{Check, Release, Status};
use crate::version;

/// The file's name on the release page.
pub const FEED: &str = "latest.json";

/// How many versions of the changelog the notes reach back: a product shows the
/// ones it missed.
const VERSIONS: usize = 30;

/// The groups of a changelog that say how a product is made. Whoever updates it
/// has no use for them; a group by any other name is shown.
const INSIDE: [&str; 17] = [
    "build",
    "build system",
    "chore",
    "chores",
    "ci",
    "continuous integration",
    "dependencies",
    "docs",
    "documentation",
    "miscellaneous",
    "miscellaneous tasks",
    "refactor",
    "refactoring",
    "style",
    "styling",
    "testing",
    "tests",
];

/// What stands under a version that had nothing else: an empty one would look
/// like a fault of the window.
const NOTHING_SEEN: &str = "Repairs inside, nothing you would see.";

/// What an installed product is told of a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feed {
    pub version: Version,
    /// The versions it follows, newest first, in the changelog's own words.
    pub notes: String,
    /// The bundle of each system the product is built for, by the updater's
    /// name for it: `windows-x86_64`.
    pub platforms: BTreeMap<String, Bundle>,
}

/// A file a product is updated with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bundle {
    /// The signature over the file and the version; empty while the product has
    /// no key to hold it to.
    pub signature: String,
    pub url: String,
}

impl Feed {
    /// The file's text.
    pub fn text(&self) -> String {
        // A struct of strings always serializes.
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    /// Whether every bundle carries a signature.
    pub fn signed(&self) -> bool {
        self.platforms.values().all(|b| !b.signature.is_empty())
    }

    /// The release in a line: `1.4.0 for windows-x86_64, signed`.
    pub fn line(&self) -> String {
        let systems: Vec<&str> = self.platforms.keys().map(String::as_str).collect();
        format!(
            "{} for {}, {}",
            self.version,
            systems.join(", "),
            if self.signed() { "signed" } else { "unsigned" }
        )
    }
}

impl Release {
    /// What the release `tag` says to an installed product, from the bundles in
    /// `dir` and the signatures beside them (`<file>.sig`).
    ///
    /// # Errors
    ///
    /// When release.toml has no `[updates]`, the changelog has no section for
    /// the version, or a bundle is missing or not signed with the key the
    /// product is built with for this very version: every problem at once.
    pub fn feed(&self, forge: &dyn Forge, tag: &str, dir: &Path) -> Result<Feed, Error> {
        let version = version::from_tag(tag)
            .ok_or_else(|| Error::Feed(vec![format!("`{tag}` is not a release tag (vX.Y.Z)")]))?;
        let updates = self
            .config
            .updates
            .as_ref()
            .ok_or_else(|| Error::Feed(vec!["release.toml has no `[updates]`".to_owned()]))?;
        let changelog = self.root.join(&self.config.project.changelog);
        let changelog = std::fs::read_to_string(&changelog).map_err(|source| Error::Read {
            path: changelog,
            source,
        })?;
        let key = self.update_key(updates)?;

        let mut problems = Vec::new();
        let notes = notes(&changelog, &version);
        if notes.is_none() {
            problems.push(format!(
                "{} has no section for {version}",
                self.config.project.changelog
            ));
        }
        let mut platforms = BTreeMap::new();
        for (system, file) in updates.names(tag, &version) {
            match signature(&dir.join(&file), key.as_ref(), &version) {
                Ok(signature) => {
                    let url = forge.asset_url(tag, &file);
                    platforms.insert(system, Bundle { signature, url });
                }
                Err(why) => problems.push(format!("{file} {why}")),
            }
        }
        if platforms.is_empty() && problems.is_empty() {
            problems.push(format!("no bundle of `[updates]` is built for {tag}"));
        }
        match notes {
            Some(notes) if problems.is_empty() => Ok(Feed {
                version,
                notes,
                platforms,
            }),
            _ => Err(Error::Feed(problems)),
        }
    }

    /// The key the product is built with; `None` when it has none yet.
    fn update_key(&self, updates: &Updates) -> Result<Option<PublicKey>, Error> {
        let path = self.root.join(&updates.config);
        let text = std::fs::read_to_string(&path).map_err(|source| Error::Read { path, source })?;
        let unread = |why: &str| Error::Feed(vec![format!("{} {why}", updates.config)]);
        let config: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| unread("is not JSON furca can read"))?;
        let key = config
            .pointer("/plugins/updater/pubkey")
            .and_then(|key| key.as_str())
            .unwrap_or_default()
            .trim();
        if key.is_empty() {
            return Ok(None);
        }
        decoded(key)
            .and_then(|key| PublicKey::decode(&key).ok())
            .map(Some)
            .ok_or_else(|| unread("has a `plugins.updater.pubkey` that is no key"))
    }

    /// Whether what an installed product reads of the release `tag` leads it
    /// there.
    pub(crate) fn feed_check(
        &self,
        tag: &str,
        version: &Version,
        forge: &dyn Forge,
    ) -> Option<Check> {
        let updates = self.config.updates.as_ref()?;
        let check = |status, summary: String, details| {
            Some(Check {
                name: "updates",
                status,
                summary,
                details,
            })
        };
        let read = forge
            .download(tag, FEED)
            .map_err(|error| error.why)
            .and_then(|bytes| {
                serde_json::from_slice::<Feed>(&bytes)
                    .map_err(|_| format!("the {FEED} of {tag} is not one furca can read"))
            });
        let feed = match read {
            Ok(feed) => feed,
            Err(why) => return check(Status::Fail, why, Vec::new()),
        };
        let mut wrong = Vec::new();
        if feed.version != *version {
            wrong.push(format!("it says {}", feed.version));
        }
        for (system, file) in updates.names(tag, version) {
            let url = forge.asset_url(tag, &file);
            match feed.platforms.get(&system) {
                None => wrong.push(format!("nothing for {system}")),
                Some(bundle) if bundle.url != url => {
                    wrong.push(format!("{system} leads to {}, not {url}", bundle.url));
                }
                Some(_) => {}
            }
        }
        if !wrong.is_empty() {
            let summary = format!("the {FEED} of {tag} does not lead to it");
            return check(Status::Fail, summary, wrong);
        }
        // A key that came after the release is no fault of the release.
        let keyed = self.update_key(updates).is_ok_and(|key| key.is_some());
        if keyed && !feed.signed() {
            let why = "no product can take it by itself: the release is from before its key";
            return check(Status::Warn, feed.line(), vec![why.to_owned()]);
        }
        check(Status::Pass, feed.line(), Vec::new())
    }
}

/// The signature beside `bundle`, held to what the product will hold it to: its
/// own key, over these bytes, for this version. Without a key there is nothing
/// to sign for, and the bundle only has to be there.
fn signature(bundle: &Path, key: Option<&PublicKey>, version: &Version) -> Result<String, String> {
    let Some(key) = key else {
        return if bundle.is_file() {
            Ok(String::new())
        } else {
            Err("is not there".to_owned())
        };
    };
    let bytes = std::fs::read(bundle).map_err(|_| "is not there".to_owned())?;
    let mut beside = bundle.as_os_str().to_owned();
    beside.push(".sig");
    let text = std::fs::read_to_string(&beside).map_err(|_| "has no signature".to_owned())?;
    let text = text.trim();
    let signature = decoded(text)
        .and_then(|signature| Signature::decode(&signature).ok())
        .ok_or("has a signature that cannot be read")?;
    key.verify(&bytes, &signature, true)
        .map_err(|_| "is not signed with the key the product is built with")?;
    // Covered by the signature, and so worth reading only after it held.
    let signed = signature
        .trusted_comment()
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
        .map(|signed| signed.trim_start_matches('v').to_owned());
    match signed {
        Some(signed) if signed == version.to_string() => Ok(text.to_owned()),
        Some(signed) => Err(format!("is signed for {signed}")),
        None => Err("is signed for no version; sign it with `--app-version`".to_owned()),
    }
}

/// Tauri wraps minisign's text in base64, keys and signatures alike.
fn decoded(text: &str) -> Option<String> {
    String::from_utf8(STANDARD.decode(text).ok()?).ok()
}

/// The newest versions of the changelog, beginning with `version`, without the
/// groups that say how the product is made. `None` when it has no section.
///
/// Every heading is written one way, whatever the changelog wears: a product
/// finds its own version in the notes by it.
fn notes(changelog: &str, version: &Version) -> Option<String> {
    let mut sections: Vec<(String, Vec<Group>)> = Vec::new();
    for line in changelog.lines() {
        if let Some(number) = section_number(line) {
            let day = line
                .split_once(number)
                .map(|(_, rest)| rest.trim_start_matches(']').trim())
                .map(|rest| rest.trim_start_matches(['-', '(']).trim_end_matches(')'))
                .map(str::trim)
                .filter(|day| !day.is_empty());
            let heading = match day {
                Some(day) => format!("## [{number}] - {day}"),
                None => format!("## [{number}]"),
            };
            sections.push((heading, vec![Group::default()]));
        } else if let Some((_, groups)) = sections.last_mut() {
            if line.starts_with("### ") {
                groups.push(Group::headed(line));
            } else if let Some(group) = groups.last_mut() {
                group.lines.push(line);
            }
        }
    }
    let own = sections
        .iter()
        .position(|(heading, _)| section_number(heading) == Some(version.to_string().as_str()))?;
    let told: Vec<String> = sections
        .drain(own..)
        .take(VERSIONS)
        .map(|(heading, groups)| {
            let shown: Vec<String> = groups.iter().filter_map(Group::shown).collect();
            let words = if shown.is_empty() {
                NOTHING_SEEN.to_owned()
            } else {
                shown.join("\n\n")
            };
            format!("{heading}\n\n{words}")
        })
        .collect();
    Some(told.join("\n\n"))
}

/// A group of a version's section: `### Features` and what is under it, or what
/// stands before the first of them.
#[derive(Default)]
struct Group<'a> {
    heading: Option<&'a str>,
    lines: Vec<&'a str>,
}

impl<'a> Group<'a> {
    fn headed(line: &'a str) -> Self {
        Self {
            heading: Some(line.trim_end()),
            lines: Vec::new(),
        }
    }

    /// The group as it is told; `None` for an empty one and for what is nobody's
    /// business outside.
    fn shown(&self) -> Option<String> {
        let words = self.lines.join("\n");
        let words = words.trim();
        if words.is_empty() {
            return None;
        }
        let Some(heading) = self.heading else {
            return Some(words.to_owned());
        };
        // A changelog may put a picture before the word.
        let name = heading
            .trim_start_matches('#')
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        (!INSIDE.contains(&name.as_str())).then(|| format!("{heading}\n{words}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGELOG: &str = "# Changelog\n\nWords of its own.\n\n\
        ## [2.0.0-alpha.1] - 2027-02-01\n\n### Features\n- Early\n\n\
        ## [1.4.0] - 2027-01-14\n\n### Features\n- **ui**: Four\n- Five\n\n### Documentation\n- A page\n\n### Bug Fixes\n- Mended\n\n\
        ## 🎉 [1.3.1] - 2027-01-02\n\n### 🧪 Testing\n- Hold it\n\n\
        ## v1.3.0 (2027-01-01)\n\nBy hand.\n\n### 🚀 New\n- Begun\n";

    fn told(version: &str) -> Option<String> {
        notes(CHANGELOG, &version.parse().expect("a version"))
    }

    #[test]
    fn the_notes_begin_with_the_version_and_say_what_a_person_would_see() {
        assert_eq!(
            told("1.4.0").as_deref(),
            Some(
                "## [1.4.0] - 2027-01-14\n\n### Features\n- **ui**: Four\n- Five\n\n### Bug Fixes\n- Mended\n\n\
                 ## [1.3.1] - 2027-01-02\n\nRepairs inside, nothing you would see.\n\n\
                 ## [1.3.0] - 2027-01-01\n\nBy hand.\n\n### 🚀 New\n- Begun"
            )
        );
    }

    #[test]
    fn a_version_the_changelog_does_not_tell_of_has_no_notes() {
        assert_eq!(told("1.5.0"), None);
        let crlf = CHANGELOG.replace('\n', "\r\n");
        let version = "1.4.0".parse().expect("a version");
        assert_eq!(notes(&crlf, &version), told("1.4.0"));
    }

    #[test]
    fn the_notes_reach_back_so_far_and_no_further() {
        let long: String = (0..40)
            .rev()
            .map(|n| format!("## [1.{n}.0]\n- {n}\n\n"))
            .collect();
        let notes = notes(&long, &"1.39.0".parse().expect("a version")).expect("notes");
        assert_eq!(notes.matches("## [").count(), VERSIONS);
        assert!(notes.ends_with("## [1.10.0]\n\n- 10"), "{notes}");
    }
}
