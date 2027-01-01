//! Asking through a network that breaks. A release goes on for an hour or
//! more, and in that time a connection drops, a name does not resolve, a
//! server answers 502: none of it says anything of the release, so none of it
//! ends one. What was asked is asked again, each time a little later, until
//! there have been too many silences in a row.

use std::fmt::Display;
use std::time::Duration;

use semver::Version;

use crate::channels::Listed;
use crate::config::Registry;
use crate::hosting::{Forge, Job, Pace, Page, Run};
use crate::registry::Registries;
use crate::verify::Web;

/// How many silences in a row are too many. With the pauses growing between
/// them that is about a quarter of an hour.
const SILENT: u32 = 8;
/// For an address a release only shows, not one it depends on: a minute.
const SILENT_LINK: u32 = 4;
/// The longest pause between two questions that got no answer.
const LONGEST: Duration = Duration::from_secs(5 * 60);

/// Why a question got no answer, and whether asking again may.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{why}")]
pub struct Unanswered {
    pub why: String,
    /// It says nothing of what was asked and may be over in a minute: the
    /// connection broke, nothing came in time, the server is down or has had
    /// enough questions for now.
    pub passing: bool,
    /// When the server said to come back, if it did.
    pub again_in: Option<Duration>,
}

impl Unanswered {
    /// A trouble that may be over the next time.
    pub fn passing(why: impl Into<String>) -> Unanswered {
        Unanswered {
            why: why.into(),
            passing: true,
            again_in: None,
        }
    }

    /// An answer, and not the one asked for: it will be the same next time.
    pub fn refusal(why: impl Into<String>) -> Unanswered {
        Unanswered {
            why: why.into(),
            passing: false,
            again_in: None,
        }
    }

    /// What the HTTP client says when no response came at all, after `told`.
    pub(crate) fn from_client(told: &str, error: &ureq::Error) -> Unanswered {
        let why = format!("{told}: {error}");
        match error {
            // These are about the question, not about the way to the server.
            ureq::Error::BadUri(_)
            | ureq::Error::Http(_)
            | ureq::Error::InvalidProxyUrl
            | ureq::Error::BodyExceedsLimit(_)
            | ureq::Error::RequireHttpsOnly(_)
            | ureq::Error::TlsRequired => Unanswered::refusal(why),
            _ => Unanswered::passing(why),
        }
    }
}

impl From<Unanswered> for String {
    fn from(error: Unanswered) -> String {
        error.why
    }
}

/// A trouble that may pass.
pub trait Passing: Display {
    fn passes(&self) -> bool;

    /// When the one asked said to come back.
    fn again_in(&self) -> Option<Duration> {
        None
    }
}

impl Passing for Unanswered {
    fn passes(&self) -> bool {
        self.passing
    }

    fn again_in(&self) -> Option<Duration> {
        self.again_in
    }
}

/// git goes to a remote over the same network.
impl Passing for furca_core::Error {
    fn passes(&self) -> bool {
        self.lost_the_remote()
    }
}

/// How to ask again: how soon the first time, and who hears of it.
#[derive(Clone, Copy)]
pub struct Patience<'a> {
    pub every: Duration,
    pub sleep: &'a dyn Fn(Duration),
    /// Told in a line each time an answer did not come.
    pub tell: &'a dyn Fn(&str),
}

impl Patience<'_> {
    /// Asks `ask` until it has an answer. A silence that may pass is waited
    /// out, each time a little longer; a refusal, or one silence too many, is
    /// returned.
    pub fn ask<T, E: Passing>(&self, ask: impl FnMut() -> Result<T, E>) -> Result<T, E> {
        self.ask_times(SILENT, ask)
    }

    fn ask_times<T, E: Passing>(
        &self,
        times: u32,
        mut ask: impl FnMut() -> Result<T, E>,
    ) -> Result<T, E> {
        let mut silent = 0;
        loop {
            let error = match ask() {
                Ok(answer) => return Ok(answer),
                Err(error) => error,
            };
            silent += 1;
            if !error.passes() || silent >= times {
                return Err(error);
            }
            let pause = error
                .again_in()
                .unwrap_or_else(|| LONGEST.min(self.every * 2_u32.pow(silent - 1)));
            // git says its troubles over several lines.
            let why = error.to_string().lines().collect::<Vec<_>>().join(" ");
            (self.tell)(&format!("{why}; asking again in {}", words(pause)));
            (self.sleep)(pause);
        }
    }
}

/// A pause in words: `15 seconds`, `4 minutes`.
fn words(pause: Duration) -> String {
    match pause.as_secs() {
        1 => "a second".to_owned(),
        seconds if seconds < 120 => format!("{seconds} seconds"),
        seconds => format!("{} minutes", seconds.div_ceil(60)),
    }
}

/// A forge, the registries or the web, asked with [`Patience`].
pub struct Patient<'a, T: ?Sized> {
    asked: &'a T,
    patience: Patience<'a>,
}

impl<'a, T: ?Sized> Patient<'a, T> {
    pub fn new(asked: &'a T, patience: Patience<'a>) -> Patient<'a, T> {
        Patient { asked, patience }
    }
}

impl<T: Forge + ?Sized> Forge for Patient<'_, T> {
    fn runs(&self, sha: &str) -> Result<Vec<Run>, Unanswered> {
        self.patience.ask(|| self.asked.runs(sha))
    }

    fn bad_jobs(&self, run: &Run) -> Result<Vec<Job>, Unanswered> {
        self.patience.ask(|| self.asked.bad_jobs(run))
    }

    fn newest_of(&self, run: &Run) -> Result<Option<Run>, Unanswered> {
        self.patience.ask(|| self.asked.newest_of(run))
    }

    fn workflows(&self) -> Result<Option<Vec<String>>, Unanswered> {
        self.patience.ask(|| self.asked.workflows())
    }

    fn last_runs(&self, workflow: &str, branch: &str) -> Result<Vec<(String, Run)>, Unanswered> {
        self.patience.ask(|| self.asked.last_runs(workflow, branch))
    }

    fn log(&self, job: &Job) -> Result<String, Unanswered> {
        self.patience.ask(|| self.asked.log(job))
    }

    fn rerun(&self, run: &Run) -> Result<(), Unanswered> {
        self.patience.ask(|| self.asked.rerun(run))
    }

    fn page(&self, tag: &str) -> Result<Option<Page>, Unanswered> {
        self.patience.ask(|| self.asked.page(tag))
    }

    fn download(&self, tag: &str, asset: &str) -> Result<Vec<u8>, Unanswered> {
        self.patience.ask(|| self.asked.download(tag, asset))
    }

    fn notes(&self, tag: &str) -> Result<Option<String>, Unanswered> {
        self.patience.ask(|| self.asked.notes(tag))
    }

    fn set_notes(&self, tag: &str, notes: &str) -> Result<(), Unanswered> {
        self.patience.ask(|| self.asked.set_notes(tag, notes))
    }

    fn drop_drafts(&self, tag: &str) -> Result<usize, Unanswered> {
        self.patience.ask(|| self.asked.drop_drafts(tag))
    }

    fn releases(&self) -> Result<Vec<Listed>, Unanswered> {
        self.patience.ask(|| self.asked.releases())
    }

    fn attach(&self, tag: &str, name: &str, bytes: &[u8]) -> Result<(), Unanswered> {
        self.patience.ask(|| self.asked.attach(tag, name, bytes))
    }

    fn actions_url(&self) -> String {
        self.asked.actions_url()
    }

    fn page_url(&self, tag: &str) -> String {
        self.asked.page_url(tag)
    }

    fn asset_url(&self, tag: &str, name: &str) -> String {
        self.asked.asset_url(tag, name)
    }

    fn pace(&self) -> Pace {
        self.asked.pace()
    }
}

impl<T: Registries + ?Sized> Registries for Patient<'_, T> {
    fn versions(&self, registry: Registry, name: &str) -> Result<Option<Vec<Version>>, Unanswered> {
        self.patience.ask(|| self.asked.versions(registry, name))
    }
}

impl<T: Web + ?Sized> Web for Patient<'_, T> {
    fn status(&self, url: &str) -> Result<u16, Unanswered> {
        self.patience
            .ask_times(SILENT_LINK, || self.asked.status(url))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    type Answer = Result<&'static str, Unanswered>;

    /// Asks a script that ends with its last answer; what came of it, the
    /// pauses made and the lines said.
    fn asked(answers: Vec<Answer>) -> (Answer, Vec<u64>, Vec<String>) {
        let answers = RefCell::new(answers);
        let slept = RefCell::new(Vec::new());
        let said = RefCell::new(Vec::new());
        let end = Patience {
            every: Duration::from_secs(15),
            sleep: &|pause| slept.borrow_mut().push(pause.as_secs()),
            tell: &|line| said.borrow_mut().push(line.to_owned()),
        }
        .ask(|| {
            let mut answers = answers.borrow_mut();
            if answers.len() > 1 {
                answers.remove(0)
            } else {
                answers[0].clone()
            }
        });
        (end, slept.into_inner(), said.into_inner())
    }

    fn silent() -> Answer {
        Err(Unanswered::passing("GitHub did not answer"))
    }

    #[test]
    fn a_silence_is_waited_out_a_little_longer_each_time() {
        let (end, slept, said) = asked(vec![silent(), silent(), silent(), silent(), Ok("here")]);
        assert_eq!(end, Ok("here"));
        assert_eq!(slept, [15, 30, 60, 120]);
        assert_eq!(said[0], "GitHub did not answer; asking again in 15 seconds");
        assert_eq!(said[3], "GitHub did not answer; asking again in 2 minutes");
    }

    #[test]
    fn a_server_that_says_when_to_come_back_is_taken_at_its_word() {
        let mut busy = Unanswered::passing("GitHub takes no more questions for now");
        busy.again_in = Some(Duration::from_secs(1500));
        let (end, slept, said) = asked(vec![Err(busy), Ok("here")]);
        assert_eq!(end, Ok("here"));
        assert_eq!(slept, [1500]);
        assert!(said[0].ends_with("asking again in 25 minutes"), "{said:?}");
    }

    #[test]
    fn a_refusal_ends_it_at_once_and_a_long_silence_in_the_end() {
        let refused: Answer = Err(Unanswered::refusal("GitHub answered 401"));
        assert_eq!(asked(vec![refused.clone()]), (refused, vec![], vec![]));

        let (end, slept, _) = asked(vec![silent()]);
        assert_eq!(end, silent());
        assert_eq!(slept, [15, 30, 60, 120, 240, 300, 300]);
    }

    #[test]
    fn a_broken_connection_passes_and_a_bad_address_does_not() {
        assert!(Unanswered::from_client("no answer", &ureq::Error::ConnectionFailed).passing);
        assert!(Unanswered::from_client("no answer", &ureq::Error::HostNotFound).passing);
        let bad = ureq::Error::BadUri("::".to_owned());
        assert!(!Unanswered::from_client("no answer", &bad).passing);
    }
}
