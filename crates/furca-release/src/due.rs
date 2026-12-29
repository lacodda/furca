//! Whether the commit a workflow runs on is a release to put out - what a CI
//! that releases in one pass asks first, and what it builds and publishes by.
//!
//! A release is due when the manifests carry a number no tag on the remote
//! has, a release commit says it - `chore(release): v1.4.0` - and nothing of
//! the next version has been committed since. So a fix pushed over a red
//! release commit goes out under the same number, and work on what comes next
//! never does.

use semver::Version;
use serde::Serialize;

use crate::commits::Change;
use crate::error::Error;
use crate::plan::Release;
use crate::version::{self, Bump};

/// What the workflow knows of the commit and the clone does not say.
#[derive(Debug, Clone, Default)]
pub struct Occasion {
    /// What started the workflow, as the forge names it: `push`, `schedule`.
    /// `None` outside of one.
    pub event: Option<String>,
    /// The branch it runs for; the clone's own when `None`.
    pub branch: Option<String>,
}

/// Whether there is a release to put out from the commit checked out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Due {
    pub project: String,
    /// The number the manifests carry.
    pub version: Version,
    pub tag: String,
    /// It is an early build of the version it leads to.
    pub early: bool,
    pub due: bool,
    /// Why not, or that it is.
    pub why: String,
}

impl Release {
    /// Whether the commit checked out is a release to put out. Asks the remote
    /// for its tag and changes nothing.
    pub fn due(&self, occasion: &Occasion) -> Result<Due, Error> {
        let tracked = self.repo.tracked_paths()?;
        let written = self.versions(&|path| tracked.iter().any(|t| t == path))?;
        let mut numbers: Vec<&str> = written.fields.iter().map(|f| f.version.as_str()).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let version = match numbers[..] {
            [one] => Version::parse(one).map_err(|_| Error::Unnumbered(one.to_owned()))?,
            _ => return Err(Error::Unnumbered(numbers.join(", "))),
        };
        let tag = version::tag(&version);
        let early = version::is_early(&version);
        let held = self.held(occasion, &tag, early)?;
        Ok(Due {
            project: self.config.project.name.clone(),
            due: held.is_none(),
            why: held.unwrap_or_else(|| format!("{tag} goes out from this commit")),
            version,
            tag,
            early,
        })
    }

    /// Why there is nothing to put out; `None` when there is.
    fn held(&self, occasion: &Occasion, tag: &str, early: bool) -> Result<Option<String>, Error> {
        if let Some(event) = occasion.event.as_deref().filter(|event| *event != "push") {
            return Ok(Some(format!("a {event} puts nothing out")));
        }
        let remote = self
            .repo
            .upstream()?
            .map_or_else(|| "origin".to_owned(), |upstream| upstream.remote);
        let branch = match &occasion.branch {
            Some(branch) => Some(branch.clone()),
            None => self.repo.head()?.branch,
        };
        let home = if early {
            Some(version::NEXT.to_owned())
        } else {
            self.repo.git().default_branch(&remote)?
        };
        if let (Some(branch), Some(home)) = (&branch, &home)
            && branch != home
        {
            return Ok(Some(format!(
                "{tag} goes out from {home}, not from {branch}"
            )));
        }
        if self
            .repo
            .git()
            .remote_ref(&remote, &format!("refs/tags/{tag}"))?
            .is_some()
        {
            return Ok(Some(format!("{tag} is out")));
        }
        // A shallow clone holds the last commits, and a release commit is one
        // of them whenever a release is due.
        let said = release_subject(tag);
        let mut release = None;
        for commit in self.repo.history(None)? {
            let commit = commit?;
            if commit.subject == said {
                release = Some(commit.id);
                break;
            }
        }
        let Some(release) = release else {
            return Ok(Some(format!("no release commit says {tag}")));
        };
        for commit in self.repo.history(Some(&release))? {
            let commit = commit?;
            let message = self.repo.message(&commit.id)?;
            let change = Change::read(commit.id.clone(), commit.subject.clone(), &message);
            if change.bump() > Bump::Patch {
                return Ok(Some(format!(
                    "what comes next has begun: {}",
                    commit.subject
                )));
            }
        }
        Ok(None)
    }
}

/// The subject of the commit that releases `tag`.
pub(crate) fn release_subject(tag: &str) -> String {
    format!("chore(release): {tag}")
}
