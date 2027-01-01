//! What a machine follows and what it heard last, in a file of its own.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::{Channel, is_early};

/// The shape of the file. One of a later shape was written by a newer version
/// of the program: it is read as far as it is understood, and never written.
const FORMAT: u32 = 1;

/// How long between looks nobody asked for.
const DAY: u64 = 24 * 60 * 60;

/// What is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Updates {
    /// The channel somebody chose; none until they did.
    pub(crate) channel: Option<Channel>,
    /// Whether to look by itself, once a day.
    pub(crate) daily: bool,
    /// When the releases were last asked, in seconds since 1970, whether or not
    /// they answered: a machine that is offline asks again tomorrow.
    pub(crate) tried: Option<u64>,
    /// When they last answered.
    pub(crate) answered: Option<u64>,
    /// The version they said was the newest.
    pub(crate) newest: Option<String>,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            channel: None,
            daily: true,
            tried: None,
            answered: None,
            newest: None,
        }
    }
}

impl Updates {
    /// The channel followed. An early build on a machine where nobody chose
    /// came from the alpha, and goes on with it.
    pub(crate) fn followed(&self, current: &str) -> Channel {
        self.channel.unwrap_or(if is_early(current) {
            Channel::Alpha
        } else {
            Channel::Stable
        })
    }

    /// Follows `channel` from now on. What was heard on the other one is no
    /// news here, so it is forgotten and the next look is due.
    pub(crate) fn turn_to(&mut self, channel: Channel, current: &str) {
        if self.followed(current) != channel {
            self.newest = None;
            self.tried = None;
            self.answered = None;
        }
        self.channel = Some(channel);
    }

    /// Whether it is time to look without being asked. A clock set back would
    /// put the last look in the future, and that is no reason never to look.
    pub(crate) fn is_due(&self, now: u64) -> bool {
        self.daily
            && self
                .tried
                .is_none_or(|tried| now < tried || now - tried >= DAY)
    }
}

/// The file with its shape written first.
#[derive(Serialize, Deserialize)]
struct Stamped {
    #[serde(default)]
    format: u32,
    #[serde(flatten)]
    updates: Updates,
}

/// The file, and what it could not be told.
///
/// A file written by a newer version is left as it is, and a disk may be full.
/// Neither is a reason to say nothing about updates, so what was not written
/// holds for as long as the program runs.
///
/// One at a time: a look writes what it heard, a press what was chosen.
pub(crate) struct Kept {
    path: Option<PathBuf>,
    unwritten: Mutex<Option<Updates>>,
}

impl Kept {
    pub(crate) fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            unwritten: Mutex::new(None),
        }
    }

    pub(crate) fn read(&self) -> Updates {
        let unwritten = self
            .unwritten
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        unwritten.clone().unwrap_or_else(|| self.on_disk())
    }

    /// Changes what is kept, and gives it as it is then.
    pub(crate) fn change(&self, edit: impl FnOnce(&mut Updates)) -> Updates {
        let mut unwritten = self
            .unwritten
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut updates = unwritten.take().unwrap_or_else(|| self.on_disk());
        edit(&mut updates);
        let written = self
            .path
            .as_deref()
            .is_some_and(|path| write(path, &updates).is_ok());
        if !written {
            *unwritten = Some(updates.clone());
        }
        updates
    }

    fn on_disk(&self) -> Updates {
        self.path
            .as_deref()
            .and_then(read)
            .map(|stamped| stamped.updates)
            .unwrap_or_default()
    }
}

/// What the file says, when it says anything: one that was cut short or edited
/// out of shape is as good as none, and the next look writes it anew.
fn read(path: &Path) -> Option<Stamped> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// The shape of the file there is, which may be one this version cannot read.
fn shape(path: &Path) -> Option<u64> {
    let bytes = std::fs::read(path).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    value.get("format")?.as_u64()
}

/// Written beside and renamed: a program that is ended halfway leaves the file
/// it had.
fn write(path: &Path, updates: &Updates) -> std::io::Result<()> {
    if shape(path).is_some_and(|shape| shape > u64::from(FORMAT)) {
        return Err(std::io::Error::other("written by a newer version"));
    }
    let text = serde_json::to_string_pretty(&Stamped {
        format: FORMAT,
        updates: updates.clone(),
    })?;
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let beside = path.with_extension("json.new");
    std::fs::write(&beside, text + "\n")?;
    std::fs::rename(&beside, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daily_look_is_once_a_day_and_can_be_turned_off() {
        let at = |tried| Updates {
            tried,
            ..Updates::default()
        };
        assert!(at(None).is_due(DAY));
        assert!(!at(Some(DAY)).is_due(2 * DAY - 1));
        assert!(at(Some(DAY)).is_due(2 * DAY));
        // The clock was set back.
        assert!(at(Some(9 * DAY)).is_due(DAY));
        let off = Updates {
            daily: false,
            ..Updates::default()
        };
        assert!(!off.is_due(DAY));
    }

    #[test]
    fn a_machine_that_never_chose_goes_on_with_the_line_it_came_from() {
        let mut updates = Updates::default();
        assert_eq!(updates.followed("1.0.0"), Channel::Stable);
        assert_eq!(updates.followed("2.0.0-alpha.1"), Channel::Alpha);
        for chosen in [Channel::Stable, Channel::Alpha] {
            updates.channel = Some(chosen);
            assert_eq!(updates.followed("1.0.0"), chosen);
            assert_eq!(updates.followed("2.0.0-alpha.1"), chosen);
        }
    }

    #[test]
    fn what_was_heard_on_the_other_channel_is_forgotten() {
        let heard = Updates {
            tried: Some(5),
            answered: Some(5),
            newest: Some("2.0.0-alpha.3".into()),
            ..Updates::default()
        };
        // Chosen again, it is the same answer.
        let mut same = heard.clone();
        same.turn_to(Channel::Stable, "1.0.0");
        assert_eq!(same.newest, heard.newest);
        let mut other = heard;
        other.turn_to(Channel::Alpha, "1.0.0");
        assert_eq!((other.newest.clone(), other.answered), (None, None));
        assert!(other.is_due(6));
    }

    #[test]
    fn what_is_kept_is_there_for_the_next_run() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("made for it").join("updates.json");
        Kept::new(Some(path.clone())).change(|updates| updates.turn_to(Channel::Alpha, "1.0.0"));
        let next = Kept::new(Some(path.clone()));
        assert_eq!(next.read().channel, Some(Channel::Alpha));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"format\": 1,"), "{text}");
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1
        );
    }

    #[test]
    fn a_file_cut_short_is_written_anew() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("updates.json");
        std::fs::write(&path, "{\"format\": 1, \"dai").unwrap();
        let kept = Kept::new(Some(path.clone()));
        assert!(kept.read().daily);
        kept.change(|updates| updates.daily = false);
        assert!(!Kept::new(Some(path)).read().daily);
    }

    #[test]
    fn a_choice_that_cannot_be_written_down_holds_while_the_program_runs() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("updates.json");
        let kept = Kept::new(Some(path.clone()));
        kept.change(|updates| updates.daily = false);
        // From now on the file is a newer version's.
        let theirs = r#"{"format":99,"daily":false,"channel":"stable","other":1}"#;
        std::fs::write(&path, theirs).unwrap();
        kept.change(|updates| updates.channel = Some(Channel::Alpha));
        kept.change(|updates| updates.tried = Some(5));
        let held = kept.read();
        assert_eq!(
            (held.channel, held.daily, held.tried),
            (Some(Channel::Alpha), false, Some(5))
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
        // And with nowhere to write at all.
        let nowhere = Kept::new(None);
        nowhere.change(|updates| updates.daily = false);
        assert!(!nowhere.read().daily);
    }
}
