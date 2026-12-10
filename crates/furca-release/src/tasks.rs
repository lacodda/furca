//! The task cards of the owner's record: what is open to be worked on in a
//! repository, and the branch each is worked on. rigger keeps them; furca asks
//! through its CLI, and tells it the branch a card was begun on when the card
//! names none.
//!
//! The record is optional here as everywhere: without rigger a person starts
//! work by a branch's name, and nothing is missed.

use std::path::Path;

use serde::Serialize;

use crate::record::{Rigger, rigger, same_place};

/// A task card, as much of it as it takes to begin work on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Task {
    /// Its key: a tracker's id such as `ACME-7310`, or the record's own.
    pub key: String,
    pub title: String,
    /// `new`, `active`, `waiting-handoff`, `frozen`.
    pub status: String,
    /// The branch it is worked on in this repository: the one the card names,
    /// or else one whose name carries the card's. `None` when there is none.
    pub branch: Option<String>,
    /// A name for a branch to begin it on, when there is none: the key, and
    /// as much of the title as a branch's name can say.
    pub proposed: String,
    /// The card is worked in this repository. One that is not is worked
    /// nowhere yet.
    pub here: bool,
}

/// How many cards are asked about at once: each is a run of rigger.
const AT_ONCE: usize = 8;

/// The most of a title a proposed name takes, so a path with the branch in it
/// stays one Windows can open.
const MOST_TITLE: usize = 40;

impl Rigger {
    /// The open cards that could be begun in the repository whose main working
    /// tree is `root`: the ones worked in it first, and then the ones worked
    /// in no repository yet. `Err` says why there is no list.
    pub fn tasks(&self, root: &Path) -> Result<Vec<Task>, String> {
        let keys = keys(&rigger(&["task", "list", "--json"])?)?;
        let mut tasks = Vec::new();
        for some in keys.chunks(AT_ONCE) {
            let read: Vec<_> = std::thread::scope(|scope| {
                let asked: Vec<_> = some
                    .iter()
                    .map(|key| scope.spawn(|| rigger(&["task", "show", key, "--json"])))
                    .collect();
                asked.into_iter().map(|asked| asked.join()).collect()
            });
            for card in read {
                let card = card.map_err(|_| "reading a card stopped halfway".to_owned())??;
                tasks.extend(task(&card, |path| same_place(path, root)));
            }
        }
        tasks.sort_by_key(|task| !task.here);
        Ok(tasks)
    }

    /// The card called `name` - by its key or an alias, not by the number the
    /// record gives it, which a branch may be called too. `None` when there is
    /// no such card, or no rigger to ask.
    pub fn task(&self, name: &str, root: &Path) -> Option<Task> {
        let card = rigger(&["task", "show", name, "--json"]).ok()?;
        if !called(&card, name) {
            return None;
        }
        // Asked for by its name, it is begun here wherever else it is worked.
        task(&card, |path| same_place(path, root)).or_else(|| task(&card, |_| true))
    }

    /// Writes that the card `key` is worked on `branch` in the repository
    /// whose main working tree is `root`. `Err` says why nothing was written:
    /// the record keeps no project there.
    pub fn task_on(&self, key: &str, root: &Path, branch: &str) -> Result<(), String> {
        let project = self
            .repositories()?
            .into_iter()
            .find(|kept| same_place(&kept.path, root))
            .ok_or("the record keeps no project at this repository")?;
        rigger(&[
            "task",
            "link",
            key,
            &project.name,
            "--branch",
            branch,
            "--json",
        ])
        .map(drop)
    }
}

/// The keys in `rigger task list --json`.
fn keys(json: &serde_json::Value) -> Result<Vec<String>, String> {
    let cards = json
        .as_array()
        .ok_or("rigger task list printed something other than a list")?;
    Ok(cards
        .iter()
        .filter_map(|card| Some(card.get("key")?.as_str()?.to_owned()))
        .collect())
}

/// Whether the card in `rigger task show --json` is called `name`.
fn called(json: &serde_json::Value, name: &str) -> bool {
    let Some(card) = json.get("card") else {
        return false;
    };
    let same = |value: &serde_json::Value| {
        value
            .as_str()
            .is_some_and(|text| text.to_lowercase() == name.to_lowercase())
    };
    card.get("key").is_some_and(same)
        || card
            .get("aliases")
            .and_then(|aliases| aliases.as_array())
            .is_some_and(|aliases| aliases.iter().any(same))
}

/// Reads a card out of `rigger task show --json`, whose shape rigger documents
/// as a contract for exactly this. `here` says whether a path is this
/// repository; a card worked only in others is none of its business.
fn task(json: &serde_json::Value, here: impl Fn(&Path) -> bool) -> Option<Task> {
    let card = json.get("card")?;
    let text = |key: &str| card.get(key).and_then(|v| v.as_str()).map(str::to_owned);
    let key = text("key")?;
    let title = text("title").unwrap_or_default();
    let none = Vec::new();
    let list = |name: &str| json.get(name).and_then(|v| v.as_array()).unwrap_or(&none);

    let links = list("links");
    let link = links.iter().find(|link| {
        link.get("path")
            .and_then(|path| path.as_str())
            .is_some_and(|path| here(Path::new(path)))
    });
    if link.is_none() && !links.is_empty() {
        return None;
    }
    let of = |link: &serde_json::Value, name: &str| {
        link.get(name).and_then(|v| v.as_str()).map(str::to_owned)
    };
    let branch = link.and_then(|link| {
        of(link, "branch").filter(|b| !b.is_empty()).or_else(|| {
            // What git says of the card there, local branches first.
            let project = of(link, "project")?;
            list("activity")
                .iter()
                .find(|seen| of(seen, "project").as_deref() == Some(&project))?
                .get("branches")?
                .as_array()?
                .first()
                .and_then(|branch| of(branch, "name"))
        })
    });
    Some(Task {
        proposed: proposed(&key, &title),
        status: text("status").unwrap_or_default(),
        here: link.is_some(),
        branch,
        title,
        key,
    })
}

/// `ACME-7310-keep-the-footer` for a card and its title: whole words of it,
/// in what every system takes in a file's name. A title in another alphabet
/// leaves the key alone.
fn proposed(key: &str, title: &str) -> String {
    let fit = |text: &str| -> String {
        text.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect()
    };
    let mut name = fit(key.trim()).trim_matches('-').to_owned();
    let mut taken = 0;
    for word in fit(title)
        .split('-')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
    {
        taken += word.len() + 1;
        if taken > MOST_TITLE {
            break;
        }
        name.push('-');
        name.push_str(&word);
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card as rigger documents `task show --json`, worked in two places.
    fn card(branch: Option<&str>) -> serde_json::Value {
        serde_json::json!({
            "card": {
                "id": 1, "key": "ACME-7310", "title": "Export drops the footer", "status": "active",
                "aliases": ["SUP-12"], "summary": null
            },
            "links": [
                { "project": "api", "path": "/src/api", "branch": "other", "role": null },
                { "project": "app", "path": "/src/app", "branch": branch, "role": null }
            ],
            "activity": [
                { "project": "app", "commits": 1, "branches": [
                    { "name": "fix/ACME-7310-rtf", "remote": null, "tip": "be33", "tip_at": "" },
                    { "name": "old/ACME-7310", "remote": "origin", "tip": "1234", "tip_at": "" }
                ] }
            ]
        })
    }

    fn at<'a>(root: &'a str) -> impl Fn(&Path) -> bool + 'a {
        move |path| path == Path::new(root)
    }

    #[test]
    fn a_card_is_begun_on_the_branch_it_names_in_this_repository() {
        let read = task(&card(Some("fix/footer")), at("/src/app")).expect("worked here");
        assert_eq!(read.branch.as_deref(), Some("fix/footer"));
        assert_eq!(read.key, "ACME-7310");
        assert!(read.here);

        // It names none: the branch git found by the card's name.
        let read = task(&card(None), at("/src/app")).expect("worked here");
        assert_eq!(read.branch.as_deref(), Some("fix/ACME-7310-rtf"));
        let mut quiet = card(None);
        quiet["activity"] = serde_json::json!([]);
        let read = task(&quiet, at("/src/app")).expect("worked here");
        assert_eq!(read.branch, None);
        assert_eq!(read.proposed, "ACME-7310-export-drops-the-footer");

        assert_eq!(task(&card(None), at("/src/web")), None, "another's work");
        let mut loose = card(None);
        loose["links"] = serde_json::json!([]);
        let read = task(&loose, at("/src/web")).expect("worked nowhere yet");
        assert!(!read.here);
        assert_eq!(read.branch, None);
    }

    #[test]
    fn a_card_is_called_by_its_key_or_an_alias_and_not_by_its_number() {
        assert!(called(&card(None), "acme-7310"));
        assert!(called(&card(None), "SUP-12"));
        assert!(!called(&card(None), "1"));
        assert!(!called(&serde_json::json!({ "error": "none" }), "1"));
    }

    #[test]
    fn a_proposed_branch_is_the_key_and_whole_words_of_the_title() {
        assert_eq!(
            proposed("ACME-1", "Fix: the \"big\" one!"),
            "ACME-1-fix-the-big-one"
        );
        assert_eq!(proposed("ACME-1", "Починить подвал"), "ACME-1");
        assert_eq!(
            proposed(
                "LOCAL-2026-12-09-1",
                "A title that goes on well past what a directory wants"
            ),
            "LOCAL-2026-12-09-1-a-title-that-goes-on-well-past-what-a"
        );
    }

    #[test]
    fn the_cards_are_listed_by_their_keys() {
        let list = serde_json::json!([{ "id": 1, "key": "ACME-1" }, { "id": 2, "key": "ACME-2" }]);
        assert_eq!(keys(&list).expect("a list"), ["ACME-1", "ACME-2"]);
        assert!(keys(&serde_json::json!({})).is_err());
    }
}
