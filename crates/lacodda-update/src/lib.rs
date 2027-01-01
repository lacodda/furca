//! Updates for a Tauri window: whether there is a newer version, what it
//! brings, and putting it in this one's place.
//!
//! Nothing is installed unasked. Once a day the newest release says its number;
//! a press brings it down, holds it to its signature and installs it. There are
//! two channels: the stable one is what everybody gets, and the alpha is early
//! builds of the next major version, `2.0.0-alpha.3`, for whoever chose it, and
//! a finished version when that is newer.
//!
//! The releases are two files each time. `channels.json`, on the page of the
//! latest stable release, says which version each channel offers; `latest.json`,
//! on the page of every release, says what it brings and where its bundles are.
//! Both are written by [furca's release engine][feed]. Neither is a question to
//! GitHub's API, which counts sixty an hour from everybody behind one address,
//! and nothing about the person or the machine is in the question.
//!
//! An [`Updater`] is managed by the app and asked from its commands. What it
//! needs of the program is in [`Program`]; what is copied before the first early
//! build is given with it, and what the window does before it goes at the press.
//!
//! [feed]: https://lacodda.github.io/furca/reference/release/

mod feed;
mod kept;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::{Error as Cause, Update, UpdaterExt};

pub use feed::Section;
use feed::{Release, newest};
use kept::{Kept, Updates};

/// How often a download says how far it is on.
const SAY_EVERY: Duration = Duration::from_millis(150);

/// What the updater needs to know of the program it updates.
#[derive(Debug, Clone, Copy)]
pub struct Program {
    /// Its name, as a person reads it in a message: `furca`.
    pub name: &'static str,
    /// Its releases, as a person sees them:
    /// `https://github.com/lacodda/furca/releases`.
    pub releases: &'static str,
    /// The environment variable that names another place that answers as they
    /// do: a mirror, or a rehearsal. What it offers is held to the same
    /// signature.
    pub variable: &'static str,
    /// The command that installs a version, for a copy that does not replace
    /// itself: an early build by its tag, `v2.0.0-alpha.3`, and with no tag the
    /// newest finished version, which is what an installer brings unasked.
    pub command: fn(Option<&str>) -> String,
}

/// Which releases a machine is offered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "UpdateChannel"))]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// Finished versions only.
    #[default]
    Stable,
    /// Early builds of the next major version, and finished ones when they are
    /// newer.
    Alpha,
}

/// Why there is no update, in words for a person.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    #[error("The releases could not be read: {0}")]
    NoAnswer(String),
    #[error("The update is not signed by {0}, so it was not installed.")]
    NotSigned(&'static str),
    #[error("{0} was not updated: {1}")]
    NotPutInPlace(&'static str, String),
    #[error("There is no newer version to install.")]
    NothingNewer,
    #[error("This copy of {0} does not replace itself.")]
    ByHand(&'static str),
    #[error("{0} was not updated: what it keeps could not be copied first: {1}")]
    NotCopied(&'static str, std::io::Error),
}

impl Problem {
    /// What went wrong between the press and the restart.
    fn of(program: &'static str, cause: &Cause) -> Self {
        match cause {
            Cause::Reqwest(cause) => Self::NoAnswer(innermost(cause)),
            Cause::Network(cause) => Self::NoAnswer(cause.clone()),
            Cause::ReleaseNotFound => Self::NoAnswer(cause.to_string()),
            Cause::Minisign(_)
            | Cause::Base64(_)
            | Cause::SignatureUtf8(_)
            | Cause::MissingSignedVersion
            | Cause::SignedVersionMismatch { .. } => Self::NotSigned(program),
            _ => Self::NotPutInPlace(program, cause.to_string()),
        }
    }
}

/// What a network error comes down to. The outermost one repeats the address;
/// the one at the bottom says that the name was not found, or nobody answered.
/// An answer that is a refusal is its number and its name.
fn innermost(error: &reqwest::Error) -> String {
    if let Some(status) = error.status() {
        return status.to_string();
    }
    let mut error: &dyn std::error::Error = error;
    while let Some(source) = error.source() {
        error = source;
    }
    error.to_string()
}

/// What the window knows of updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "UpdateStanding"))]
pub struct Standing {
    /// The version that is running.
    pub version: String,
    /// The channel it follows.
    pub channel: Channel,
    /// Whether it looks by itself, once a day.
    pub daily: bool,
    /// When the releases last answered, in seconds since 1970.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub answered: Option<u64>,
    /// The version that is out, when it is newer than this one.
    pub newer: Option<String>,
    /// This is an early build of the next major version.
    pub early: bool,
}

impl Standing {
    fn of(updates: &Updates, current: &str) -> Self {
        Self {
            version: current.to_owned(),
            channel: updates.followed(current),
            daily: updates.daily,
            answered: updates.answered,
            newer: updates
                .newest
                .clone()
                .filter(|newest| is_newer(newest, current)),
            early: is_early(current),
        }
    }
}

/// What is offered: every version on the way, and how it gets here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "UpdateOffer"))]
pub struct Offer {
    pub version: String,
    /// What each version since this one brings, newest first.
    pub sections: Vec<Section>,
    /// The page of the release.
    pub page: String,
    /// The command that updates a copy that does not replace itself; none for
    /// one that does.
    pub by_hand: Option<String>,
}

/// How far a download is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "UpdateProgress"))]
pub struct Progress {
    /// Bytes that are down.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub done: u64,
    /// Bytes there are, when the server says.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub whole: Option<u64>,
}

/// What the program does when it is about to be replaced.
type Leaving = Arc<dyn Fn() + Send + Sync>;

/// Copies what the program keeps, before the first early build is put over the
/// finished version of this number.
type BeforeEarly = Box<dyn Fn(&str) -> std::io::Result<()> + Send + Sync>;

/// An update that was brought down and is not in place yet.
struct Brought {
    update: Update,
    bytes: Vec<u8>,
    leaving: Leaving,
}

/// The updates of one program: managed by the app, and asked from its commands.
pub struct Updater {
    program: Program,
    kept: Kept,
    before_early: BeforeEarly,
    /// The release last heard of.
    heard: Mutex<Option<Release>>,
    brought: Mutex<Option<Brought>>,
    /// One question at a time: the daily look and a press on the button may
    /// come together.
    asking: tauri::async_runtime::Mutex<()>,
}

impl Updater {
    /// `file` keeps the channel, whether to look, and what was heard. It
    /// belongs in a directory of this machine and not in one that roams: which
    /// version is installed is a fact about one machine. Without a file nothing
    /// is remembered after the program ends.
    ///
    /// `before_early` copies what the program keeps. It is called with this
    /// version's number before the first early build takes a finished one's
    /// place, and before the command that would do it is shown. The way back
    /// from an early build is that copy, so without it there is no update.
    #[must_use]
    pub fn new(
        program: Program,
        file: Option<PathBuf>,
        before_early: impl Fn(&str) -> std::io::Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self {
            program,
            kept: Kept::new(file),
            before_early: Box::new(before_early),
            heard: Mutex::default(),
            brought: Mutex::default(),
            asking: tauri::async_runtime::Mutex::default(),
        }
    }

    /// What is known, without asking anybody.
    pub fn standing<R: Runtime>(&self, app: &AppHandle<R>) -> Standing {
        Standing::of(&self.kept.read(), &version_of(app))
    }

    /// Looks for a newer release: when `asked` to, and otherwise once a day. A
    /// look nobody asked for has nobody to answer to, so it does not fail.
    ///
    /// # Errors
    ///
    /// When it was asked for and the releases did not answer.
    pub async fn look<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        asked: bool,
    ) -> Result<Standing, Problem> {
        if !asked && !self.kept.read().is_due(now()) {
            return Ok(self.standing(app));
        }
        let current = version_of(app);
        match self.ask(&current).await {
            Ok(_) => Ok(self.standing(app)),
            Err(problem) if asked => Err(problem),
            Err(_) => Ok(self.standing(app)),
        }
    }

    /// Follows `channel` from now on. What was heard on the other one is
    /// forgotten, and the next look is due.
    pub fn follow<R: Runtime>(&self, app: &AppHandle<R>, channel: Channel) -> Standing {
        let current = version_of(app);
        let updates = self
            .kept
            .change(|updates| updates.turn_to(channel, &current));
        if updates.newest.is_none() {
            *hold(&self.heard) = None;
        }
        Standing::of(&updates, &current)
    }

    /// Looks once a day from now on, or only when asked.
    pub fn look_daily<R: Runtime>(&self, app: &AppHandle<R>, daily: bool) -> Standing {
        let updates = self.kept.change(|updates| updates.daily = daily);
        Standing::of(&updates, &version_of(app))
    }

    /// What the newer release brings.
    ///
    /// # Errors
    ///
    /// When there is none, the releases did not answer, or the copy before the
    /// first early build could not be made.
    pub async fn offer<R: Runtime>(&self, app: &AppHandle<R>) -> Result<Offer, Problem> {
        let current = version_of(app);
        let release = self.newer(&current).await?;
        let by_hand = if replaces_itself(app) {
            None
        } else {
            // Nobody comes back here between the command and the new version.
            self.copied_before(&release.version, &current)?;
            Some(command_for(&self.program, &release.version))
        };
        Ok(Offer {
            sections: release.news(&current),
            page: format!("{}/tag/v{}", self.place(), release.version),
            by_hand,
            version: release.version,
        })
    }

    /// Copies what the program keeps, when `next` is the first early build over
    /// a finished version.
    fn copied_before(&self, next: &str, current: &str) -> Result<(), Problem> {
        if !is_early(next) || is_early(current) {
            return Ok(());
        }
        (self.before_early)(current).map_err(|cause| Problem::NotCopied(self.program.name, cause))
    }

    /// Brings the newer release down and holds it to its signature. Nothing of
    /// this version has changed when it returns, and nobody has been asked to
    /// stop.
    ///
    /// `leaving` is called once, when this version is about to end: on Windows
    /// by the installer's start, elsewhere before the restart. A program with
    /// `tauri-plugin-single-instance` lets go of it there, or the new version
    /// finds the old one open, hands over to it and ends.
    ///
    /// # Errors
    ///
    /// When this copy does not replace itself, the download broke off, or what
    /// came is not signed with the program's key for the version it says it is.
    pub async fn bring<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        leaving: impl Fn() + Send + Sync + 'static,
        mut told: impl FnMut(Progress) + Send,
    ) -> Result<(), Problem> {
        let name = self.program.name;
        if !replaces_itself(app) {
            return Err(Problem::ByHand(name));
        }
        let release = self.newer(&version_of(app)).await?;
        let leaving: Leaving = Arc::new(leaving);
        let before_exit = Arc::clone(&leaving);
        let update = app
            .updater_builder()
            // Started again without what this one was started with: that may
            // name a file closed since, by a path from a folder the new one is
            // not in.
            .restart_after_install(false)
            .installer_arg("/R")
            .on_before_exit(move || before_exit())
            .build()
            // The signature is held to the version the release says it is: an
            // old installer, truly signed, does not pass for a new one.
            .and_then(|updater| updater.restore_update(release.raw))
            .map_err(|cause| Problem::of(name, &cause))?
            .ok_or(Problem::NothingNewer)?;

        let mut done = 0;
        let mut said: Option<Instant> = None;
        let on_chunk = |count: usize, whole: Option<u64>| {
            done += count as u64;
            if said.is_none_or(|said| said.elapsed() >= SAY_EVERY) || Some(done) == whole {
                said = Some(Instant::now());
                told(Progress { done, whole });
            }
        };
        let bytes = update
            .download(on_chunk, || {})
            .await
            .map_err(|cause| Problem::of(name, &cause))?;
        *hold(&self.brought) = Some(Brought {
            update,
            bytes,
            leaving,
        });
        Ok(())
    }

    /// Puts what was brought down in this version's place and starts it. On
    /// Windows the installer takes over, and this process is gone before the
    /// call returns.
    ///
    /// # Errors
    ///
    /// When nothing was brought down, the copy could not be made, or the
    /// system did not let the new version into its place.
    pub async fn install<R: Runtime>(&self, app: &AppHandle<R>) -> Result<(), Problem> {
        let name = self.program.name;
        let Brought {
            update,
            bytes,
            leaving,
        } = hold(&self.brought).take().ok_or(Problem::NothingNewer)?;
        self.copied_before(&update.version, &version_of(app))?;
        tauri::async_runtime::spawn_blocking(move || update.install(bytes))
            .await
            .map_err(|cause| Problem::NotPutInPlace(name, cause.to_string()))?
            .map_err(|cause| Problem::of(name, &cause))?;
        leaving();
        let mut env = app.env();
        env.args_os.truncate(1);
        app.cleanup_before_exit();
        tauri::process::restart(&env)
    }

    /// Asks for the newest release and writes down what was heard.
    async fn ask(&self, current: &str) -> Result<Option<Release>, Problem> {
        let _one = self.asking.lock().await;
        let channel = self.kept.read().followed(current);
        let system = tauri_plugin_updater::target();
        let answer = newest(self.program.name, &self.place(), channel, system.as_deref()).await;
        let at = now();
        let release = match answer {
            Ok(release) => release,
            Err(problem) => {
                self.kept.change(|updates| updates.tried = Some(at));
                return Err(problem);
            }
        };
        let mut still = false;
        self.kept.change(|updates| {
            // Somebody chose the other channel while this was being asked: what
            // was heard is the answer to the question before, and the one they
            // ask now is still to be answered.
            still = updates.followed(current) == channel;
            if still {
                updates.tried = Some(at);
                updates.answered = Some(at);
                updates.newest = release.as_ref().map(|release| release.version.clone());
            }
        });
        if still {
            hold(&self.heard).clone_from(&release);
        }
        Ok(release)
    }

    /// The newer release: the one heard of already, or the answer to asking now.
    async fn newer(&self, current: &str) -> Result<Release, Problem> {
        let known = hold(&self.heard).clone();
        let release = match known {
            Some(release) => Some(release),
            None => self.ask(current).await?,
        };
        release
            .filter(|release| is_newer(&release.version, current))
            .ok_or(Problem::NothingNewer)
    }

    /// The place the releases are at.
    fn place(&self) -> String {
        std::env::var(self.program.variable)
            .ok()
            .filter(|place| !place.is_empty())
            .unwrap_or_else(|| self.program.releases.to_owned())
            .trim_end_matches('/')
            .to_owned()
    }
}

/// What a lock holds, whatever became of who held it before: nothing kept here
/// is ever half changed.
fn hold<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Whether `latest` is a later version than `current`: `2.0.0` after
/// `2.0.0-alpha.3`, and that after every `1.x`.
fn is_newer(latest: &str, current: &str) -> bool {
    match (Version::parse(latest), Version::parse(current)) {
        (Ok(latest), Ok(current)) => latest > current,
        _ => false,
    }
}

fn is_early(version: &str) -> bool {
    Version::parse(version).is_ok_and(|version| !version.pre.is_empty())
}

/// The command a person runs to get `version`. An installer left to itself
/// brings the newest finished version, so an early build is asked for by name.
fn command_for(program: &Program, version: &str) -> String {
    let tag = is_early(version).then(|| format!("v{version}"));
    (program.command)(tag.as_deref())
}

fn version_of<R: Runtime>(app: &AppHandle<R>) -> String {
    app.package_info().version.to_string()
}

/// Whether an update can be told from a file somebody else made. A program
/// trusts the key it was built with, and one built without a key has nothing to
/// hold an update to.
fn knows_the_key(plugins: &tauri::utils::config::PluginConfig) -> bool {
    plugins
        .0
        .get("updater")
        .and_then(|updater| updater.get("pubkey"))
        .and_then(Value::as_str)
        .is_some_and(|key| !key.trim().is_empty())
}

/// Whether the installer put this copy where it is, and so can put another in
/// its place.
///
/// The bundle's own word is not enough on Windows: a program packed from what
/// the setup installs says it came from the setup wherever it is unpacked - and
/// the setup would update the one in its usual place instead. Where the setup
/// put it, its uninstaller stands beside it.
fn put_by_installer() -> bool {
    use tauri::utils::config::BundleType;
    match tauri::utils::platform::bundle_type() {
        Some(BundleType::Nsis) => std::env::current_exe()
            .ok()
            .and_then(|program| Some(program.parent()?.join("uninstall.exe").is_file()))
            .unwrap_or(false),
        Some(BundleType::AppImage) => std::env::var_os("APPIMAGE").is_some(),
        Some(BundleType::App) => true,
        _ => false,
    }
}

fn replaces_itself<R: Runtime>(app: &AppHandle<R>) -> bool {
    knows_the_key(&app.config().plugins) && put_by_installer()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_early_build_stands_between_two_majors() {
        let order = ["1.99.0", "2.0.0-alpha.2", "2.0.0-alpha.10", "2.0.0"];
        for pair in order.windows(2) {
            assert!(is_newer(pair[1], pair[0]), "{pair:?}");
            assert!(!is_newer(pair[0], pair[1]), "{pair:?}");
        }
        assert!(!is_newer("2.0.0", "2.0.0") && !is_newer("nightly", "2.0.0"));
        assert!(is_early("2.0.0-alpha.1") && !is_early("2.0.0"));
    }

    #[test]
    fn only_a_later_version_is_said_to_be_out() {
        let said = |newest: &str| {
            let updates = Updates {
                newest: Some(newest.into()),
                ..Updates::default()
            };
            Standing::of(&updates, "1.4.0").newer
        };
        assert_eq!(said("1.5.0").as_deref(), Some("1.5.0"));
        // Written down before the update that brought this very version.
        assert_eq!(said("1.4.0"), None);
        assert_eq!(said("1.3.0"), None);
    }

    #[test]
    fn a_program_built_without_a_key_installs_nothing_by_itself() {
        let with = |updater: Value| {
            let plugins = serde_json::json!({ "updater": updater });
            serde_json::from_value::<tauri::utils::config::PluginConfig>(plugins).unwrap()
        };
        assert!(knows_the_key(&with(
            serde_json::json!({ "pubkey": "dW50" })
        )));
        assert!(!knows_the_key(&with(serde_json::json!({ "pubkey": " " }))));
        assert!(!knows_the_key(&with(serde_json::json!({}))));
    }

    const PROGRAM: Program = Program {
        name: "app",
        releases: "https://example.com/releases",
        variable: "LACODDA_UPDATE_TEST_RELEASES",
        command: |tag| match tag {
            Some(tag) => format!("get app {tag}"),
            None => "get app".to_owned(),
        },
    };

    #[test]
    fn an_early_build_is_asked_for_by_name() {
        assert_eq!(command_for(&PROGRAM, "1.5.0"), "get app");
        assert_eq!(
            command_for(&PROGRAM, "2.0.0-alpha.3"),
            "get app v2.0.0-alpha.3"
        );
    }

    #[test]
    fn a_way_back_is_made_before_the_first_early_build_and_no_other() {
        let copied = Arc::new(Mutex::new(Vec::new()));
        let told = Arc::clone(&copied);
        let updater = Updater::new(PROGRAM, None, move |current| {
            hold(&told).push(current.to_owned());
            Ok(())
        });
        updater.copied_before("1.5.0", "1.4.0").unwrap();
        updater
            .copied_before("2.0.0-alpha.2", "2.0.0-alpha.1")
            .unwrap();
        assert!(hold(&copied).is_empty());
        updater.copied_before("2.0.0-alpha.1", "1.4.0").unwrap();
        assert_eq!(*hold(&copied), ["1.4.0"]);

        let updater = Updater::new(PROGRAM, None, |_| Err(std::io::Error::other("disk full")));
        let refused = updater.copied_before("2.0.0-alpha.1", "1.4.0").unwrap_err();
        assert!(refused.to_string().ends_with("disk full"), "{refused}");
    }

    #[test]
    fn a_problem_says_whose_it_is() {
        let said = Problem::of("app", &Cause::MissingSignedVersion).to_string();
        assert_eq!(
            said,
            "The update is not signed by app, so it was not installed."
        );
        let said = Problem::of("app", &Cause::EmptyEndpoints).to_string();
        assert!(said.starts_with("app was not updated: "), "{said}");
    }
}
