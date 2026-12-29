//! Giving a release up: one that cannot be carried on, because what its tag
//! starts fails for a reason only another commit mends (ADR 0029).
//!
//! What went out stays out - a tag is never moved and a published version is
//! never taken back - so there is little to undo: the edits of a run stopped
//! before its commit, the draft of a page nobody has seen, and the checkpoint
//! that keeps the next run from starting.

use serde::Serialize;

use super::{CHECKPOINT, Error, LOCK, Patience, Release, Runner, bump, hold, load, remove, short};
use crate::hosting::Forge;
use crate::patience::Patient;

/// What became of giving a release up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Abandoned {
    pub project: String,
    /// The release's tag; `None` when none was under way.
    pub tag: Option<String>,
    /// It is given up, and the next run starts from a fresh plan.
    pub given_up: bool,
    pub summary: String,
    pub details: Vec<String>,
}

impl Release {
    /// Gives up the release that is under way here. Refused when it is out
    /// whole - there is nothing left to give up, and `resume` finishes it - and
    /// while a run of it is going.
    pub fn abandon(&self, runner: &Runner) -> Result<Abandoned, Error> {
        let mut out = Abandoned {
            project: self.config.project.name.clone(),
            tag: None,
            given_up: false,
            summary: String::new(),
            details: Vec::new(),
        };
        let Some(_held) = hold(&self.repo.git_dir().join(LOCK))? else {
            out.summary =
                "a run of this release is going already, in a terminal or a window".to_owned();
            return Ok(out);
        };
        let path = self.checkpoint_path();
        let Some(state) = load(&path)? else {
            out.summary = "no release is under way here".to_owned();
            return Ok(out);
        };
        let tag = state.tag.clone();
        out.tag = Some(tag.clone());

        let Some(commit) = state.commit.clone() else {
            let changed = bump::take_back(&self.root, &state.touched)?;
            if changed.is_empty() {
                remove(&path)?;
                out.given_up = true;
                out.summary = format!("{tag} is given up before its commit: its edits went back");
            } else {
                out.summary = format!("the edits of {tag} were changed since");
                out.details = changed
                    .iter()
                    .map(|p| format!("{p}: put it back as it was, or commit it"))
                    .chain([format!("then delete .git/{CHECKPOINT}")])
                    .collect();
            }
            return Ok(out);
        };

        let url = self.push_url(&state.remote)?;
        let Some(forge) = (runner.forge)(&url, self.config.ci.provider) else {
            out.summary = self.no_forge(&state.remote, &url);
            return Ok(out);
        };
        let line = |line: &str| runner.say("publish", line);
        let patience = Patience {
            every: forge.pace().every,
            sleep: runner.sleep,
            tell: &line,
        };
        let registries = Patient::new(runner.registries, patience);
        let forge = &Patient::new(forge.as_ref(), patience);

        let tagged = match &state.tagged {
            Some(tagged) => Some(tagged.clone()),
            None => self.standing_tag(runner, "tag", &state, &commit)?,
        };
        let page = forge.page(&tag)?.filter(|page| !page.draft);
        if let Some(tagged) = &tagged {
            let missing = self.missing_from_registries(&registries, &state.version)?;
            let held = self.config.package.len() - missing.len();
            let page_whole = match &self.config.page {
                Some(_) => self.is_out_whole(&state, forge)?,
                // Nothing says what the page should hold: with packages it is
                // they that are the release, and without them the page is.
                None => page.is_some() || !self.config.package.is_empty(),
            };
            if missing.is_empty() && page_whole {
                out.summary = format!("{tag} is out: there is nothing to give up");
                out.details = vec!["`furca release resume` finishes it".to_owned()];
                return Ok(out);
            }
            out.details.push(format!(
                "{tag} stays on {}: a tag is never moved, and its number is spent",
                short(tagged)
            ));
            if held > 0 {
                out.details.push(format!(
                    "{} is in a registry already and stays there; not in {}",
                    state.version,
                    missing.join(", ")
                ));
            }
            if let Some(page) = &page {
                out.details
                    .push(format!("its page is out and stays: {}", page.url));
            }
        } else {
            out.details.push(format!(
                "nothing is tagged, so {} is free: the next run takes it again, from HEAD",
                state.version
            ));
            out.details.push(format!(
                "{} is written in {} already; what has been committed since is not in it",
                state.version, self.config.project.changelog
            ));
        }
        // Not reached is said and holds nothing up: a draft nobody sees is no
        // reason to keep the next release waiting.
        match forge.drop_drafts(&tag) {
            Ok(0) => {}
            Ok(_) => out
                .details
                .push(format!("the draft of its page is deleted, {tag}")),
            Err(why) => out
                .details
                .push(format!("a draft of its page may be left: {why}")),
        }
        remove(&path)?;
        out.given_up = true;
        out.summary = match &tagged {
            Some(_) => format!("{tag} is given up: the next run starts the release after it"),
            None => format!("{tag} is given up before its tag"),
        };
        if tagged.is_some()
            && let Some(record) = runner.record
        {
            let line = format!(
                "{tag} was tagged and given up before it was out: the release after it carries its changes."
            );
            match record.given_up(&self.config.project.name, &self.root, &line) {
                Ok(()) => out.details.push("the record has it".to_owned()),
                Err(why) => out.details.push(format!("the record was not told: {why}")),
            }
        }
        Ok(out)
    }
}
