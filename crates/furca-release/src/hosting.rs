//! The forge a repository is pushed to, as far as a release needs it: which
//! workflow runs a commit has, how they ended and why one failed, whether a
//! release page went out for a tag, and the files on it.
//!
//! Two forges are read: GitHub (Actions) and Forgejo (Forgejo Actions, the
//! `actions/runs` API of Forgejo 11 and later). Both are asked over HTTPS
//! with a token when there is one - `GH_TOKEN`, `GITHUB_TOKEN` or the `gh`
//! CLI's own for GitHub, `FORGEJO_TOKEN` for Forgejo - and anonymously
//! otherwise, which a public repository allows at a lower rate. A token is
//! sent and never printed.
//!
//! A question may get no answer: the network breaks, or the forge is down or
//! has had enough of them. [`Unanswered`] says whether that passes.

use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::channels::Listed;
use crate::config::Provider;
use crate::patience::Unanswered;

mod job;
mod silent;
mod wait;

pub use job::{Job, excerpt, failures, lacked_machines};
pub use silent::{Silent, WORKFLOWS, silent, starts_on_push};
pub use wait::{Pace, Waited, Watch, replaced, states};

/// The longest a forge is taken at its word about when to ask again: GitHub
/// counts its questions by the hour.
const AN_HOUR: Duration = Duration::from_secs(60 * 60);

/// One workflow run on a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Run {
    pub id: u64,
    /// Which time it runs: a run started again keeps its id and counts on.
    pub attempt: u64,
    /// The workflow's file name, such as `ci.yml`.
    pub workflow: String,
    /// The name the workflow gives itself.
    pub name: String,
    /// What started it: `push`, `workflow_dispatch`, ...
    pub event: String,
    /// The branch or tag the run was started for.
    pub reference: Option<String>,
    pub state: State,
    pub url: String,
    /// The commit it ran on, when that is not the one asked about: a newer
    /// push cancelled the run there was and started this one in its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer_commit: Option<String>,
}

impl Run {
    /// How it stands, and where when that is another commit.
    pub fn stands(&self) -> String {
        match &self.newer_commit {
            Some(commit) => format!(
                "{} on {}",
                self.state.word(),
                &commit[..commit.len().min(7)]
            ),
            None => self.state.word().to_owned(),
        }
    }
}

/// Where a run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Queued, waiting or running.
    Pending,
    Success,
    /// Ended without running anything that could fail: skipped, neutral.
    Skipped,
    Cancelled,
    /// The forge found no machine for it and gave it up: it says nothing of
    /// the commit, and is waited for ([`Watch`]).
    Dropped,
    /// Failed, timed out, or could not start.
    Failure,
}

impl State {
    pub fn done(self) -> bool {
        self != State::Pending
    }

    /// Ended without a word against the commit.
    pub fn green(self) -> bool {
        matches!(self, State::Success | State::Skipped)
    }

    /// Ended with one, or by somebody's hand.
    pub fn red(self) -> bool {
        matches!(self, State::Failure | State::Cancelled)
    }

    pub fn word(self) -> &'static str {
        match self {
            State::Pending => "running",
            State::Success => "passed",
            State::Skipped => "skipped",
            State::Cancelled => "cancelled",
            State::Dropped => "no machine",
            State::Failure => "failed",
        }
    }
}

/// A release page for a tag, as the forge shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Page {
    pub draft: bool,
    /// It is marked as an early build: the forge does not offer it as the
    /// latest release.
    #[serde(default)]
    pub prerelease: bool,
    /// The names of the files attached to it.
    pub assets: Vec<String>,
    pub url: String,
}

/// The forge behind a remote's address, as `provider` names it; `None` when the
/// address is not one furca can read.
pub fn forge_at(url: &str, provider: Option<Provider>) -> Option<Box<dyn Forge>> {
    let place = Place::from_url(url, provider)?;
    Some(Box::new(Http::new(place)))
}

/// What the run, `furca checks` and `furca push --wait-ci` ask of a forge.
pub trait Forge {
    /// Every workflow run on the commit `sha`, the newest run of each
    /// workflow, event and reference only.
    fn runs(&self, sha: &str) -> Result<Vec<Run>, Unanswered>;

    /// The jobs of `run` that did not end well, without their logs. A forge
    /// that tells nothing of its jobs names none.
    fn bad_jobs(&self, run: &Run) -> Result<Vec<Job>, Unanswered>;

    /// The newest run of the workflow of `run`, on whatever commit, for the
    /// same event and reference; `None` when there is none, or the forge is
    /// not one that can be asked.
    fn newest_of(&self, run: &Run) -> Result<Option<Run>, Unanswered>;

    /// The file names of the workflows the forge would start: one that was
    /// switched off is not among them. `None` when the forge is not one that
    /// can be asked.
    fn workflows(&self) -> Result<Option<Vec<String>>, Unanswered>;

    /// The last runs of `workflow` on `branch`, whatever started them, the
    /// newest first and a hundred at most: each with the commit it ran on.
    fn last_runs(&self, workflow: &str, branch: &str) -> Result<Vec<(String, Run)>, Unanswered>;

    /// The whole log of `job`.
    fn log(&self, job: &Job) -> Result<String, Unanswered>;

    /// Starts the jobs of `run` that did not end well again.
    fn rerun(&self, run: &Run) -> Result<(), Unanswered>;

    /// The release page of `tag`; `None` when there is none.
    fn page(&self, tag: &str) -> Result<Option<Page>, Unanswered>;

    /// The bytes of the file `asset` on the release page of `tag`.
    fn download(&self, tag: &str, asset: &str) -> Result<Vec<u8>, Unanswered>;

    /// The notes on the release page of `tag`; `None` when there is no page.
    fn notes(&self, tag: &str) -> Result<Option<String>, Unanswered>;

    /// Writes the notes on the release page of `tag`.
    fn set_notes(&self, tag: &str, notes: &str) -> Result<(), Unanswered>;

    /// Deletes the drafts laid out for `tag`, which nobody but the
    /// repository's own people has seen, and says how many there were. A page
    /// that is out is never touched.
    fn drop_drafts(&self, tag: &str) -> Result<usize, Unanswered>;

    /// The newest releases the repository has, a hundred at most, drafts among
    /// them when the forge shows them to furca.
    fn releases(&self) -> Result<Vec<Listed>, Unanswered>;

    /// Puts the file `name` on the release page of `tag`, in place of the one
    /// it may have under that name.
    fn attach(&self, tag: &str, name: &str, bytes: &[u8]) -> Result<(), Unanswered>;

    /// Where a person sees the repository's runs.
    fn actions_url(&self) -> String;

    /// Where a person sees the release page of `tag`, once it is out.
    fn page_url(&self, tag: &str) -> String;

    /// Where the file `name` of the release `tag` is taken from, once it is out.
    fn asset_url(&self, tag: &str, name: &str) -> String;

    /// How often a wait may ask this forge.
    fn pace(&self) -> Pace;
}

/// A repository on a forge, read from a remote's address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    pub provider: Provider,
    /// The forge's web address: `https://github.com`.
    pub web: String,
    pub owner: String,
    pub repo: String,
}

impl Place {
    /// Reads a remote's address - `https://host/owner/repo(.git)`,
    /// `git@host:owner/repo.git`, `ssh://git@host:port/owner/repo` - as a
    /// repository on a forge. `provider` is what `release.toml` says; without
    /// it, github.com is GitHub and any other host is Forgejo.
    ///
    /// An address over SSH says nothing about the web: the forge is taken to
    /// answer HTTPS on the same host.
    pub fn from_url(url: &str, provider: Option<Provider>) -> Option<Place> {
        let (scheme, rest) = match url.split_once("://") {
            Some((scheme, rest)) => (scheme, rest),
            None => ("scp", url),
        };
        let (host, path) = match scheme {
            "http" | "https" | "ssh" | "git" => rest.split_once('/')?,
            // `user@host:owner/repo.git`. One letter before the colon is a
            // drive, `C:/git/app.git`, as git itself reads it on Windows.
            "scp" => rest
                .split_once(':')
                .filter(|(host, _)| !(host.len() == 1 && host.is_ascii()))?,
            _ => return None,
        };
        let host = host.rsplit('@').next()?;
        let host = match scheme {
            "http" | "https" => host.to_owned(),
            // An SSH port is not the web's port.
            _ => host.split(':').next()?.to_owned(),
        };
        let web_scheme = if scheme == "http" { "http" } else { "https" };
        let path = path.trim_matches('/').trim_end_matches(".git");
        let (owner, repo) = path.rsplit_once('/')?;
        if host.is_empty() || owner.is_empty() || repo.is_empty() || repo.contains('/') {
            return None;
        }
        let provider = provider.unwrap_or(if host.eq_ignore_ascii_case("github.com") {
            Provider::Github
        } else {
            Provider::Forgejo
        });
        Some(Place {
            provider,
            web: format!("{web_scheme}://{host}"),
            owner: owner.to_owned(),
            repo: repo.to_owned(),
        })
    }

    /// Whether it is on github.com: the one host that is a forge of a known
    /// kind whatever `release.toml` calls it.
    pub(crate) fn on_github_com(&self) -> bool {
        self.web
            .split_once("://")
            .is_some_and(|(_, host)| host.eq_ignore_ascii_case("github.com"))
    }

    fn api(&self) -> String {
        match self.provider {
            Provider::Github if self.web == "https://github.com" => {
                "https://api.github.com".to_owned()
            }
            Provider::Github => format!("{}/api/v3", self.web),
            Provider::Forgejo => format!("{}/api/v1", self.web),
        }
    }
}

/// A forge asked over HTTPS.
pub struct Http {
    place: Place,
    token: Option<String>,
    agent: ureq::Agent,
}

impl Http {
    /// A client for `place`, with the token the environment offers.
    pub fn new(place: Place) -> Http {
        let token = token(place.provider, &place.web);
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(concat!(
                "furca/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/lacodda/furca)"
            ))
            .http_status_as_error(false)
            .build();
        Http {
            place,
            token,
            agent: config.into(),
        }
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    /// Whether the forge is asked with a token: without one GitHub allows
    /// sixty questions an hour, so a wait asks less often.
    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    /// A request to `url` with the forge's headers and the token, if any.
    fn request(
        &self,
        url: &str,
        accept: &str,
    ) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.headed(self.agent.get(url), accept)
    }

    /// `request` with the forge's headers and the token, if any.
    fn headed<B>(&self, request: ureq::RequestBuilder<B>, accept: &str) -> ureq::RequestBuilder<B> {
        let mut request = request.header("Accept", accept);
        if self.place.provider == Provider::Github {
            request = request.header("X-GitHub-Api-Version", "2022-11-28");
        }
        if let Some(token) = &self.token {
            let value = match self.place.provider {
                Provider::Github => format!("Bearer {token}"),
                Provider::Forgejo => format!("token {token}"),
            };
            request = request.header("Authorization", value.as_str());
        }
        request
    }

    /// The JSON at `path`; `None` when there is nothing there.
    fn get(&self, path: &str) -> Result<Option<serde_json::Value>, Unanswered> {
        let url = format!("{}{path}", self.place.api());
        let label = self.place.provider.label();
        let mut response = self
            .request(&url, "application/json")
            .call()
            .map_err(|e| Unanswered::from_client(&format!("{label} did not answer"), &e))?;
        match response.status().as_u16() {
            200 => response.body_mut().read_json().map(Some).map_err(|e| {
                // A connection that breaks half way through leaves half a body.
                Unanswered::passing(format!("{label} sent what is not JSON: {e}"))
            }),
            404 => Ok(None),
            _ => Err(self.refused(&response, path)),
        }
    }

    /// What an answer other than the one asked for says: that the forge is
    /// down or has had enough questions, which passes, or that it will not.
    fn refused<B>(&self, response: &ureq::http::Response<B>, what: &str) -> Unanswered {
        let label = self.place.provider.label();
        let status = response.status().as_u16();
        let number = |name: &str| {
            response
                .headers()
                .get(name)?
                .to_str()
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        };
        let spent = number("x-ratelimit-remaining") == Some(0);
        let after = number("retry-after").map(Duration::from_secs);
        let mut told = Unanswered::refusal(match status {
            403 | 429 if self.token.is_none() => {
                format!("{label} refused an anonymous question ({status}); give it a token")
            }
            403 | 429 if spent || after.is_some() => {
                format!("{label} takes no more questions for now ({status})")
            }
            _ => format!("{label} answered {status} for {what}"),
        });
        told.passing = matches!(status, 408 | 429 | 500..=599)
            || (status == 403 && (spent || after.is_some()));
        if told.passing {
            told.again_in = after
                .or_else(|| {
                    let reset = UNIX_EPOCH + Duration::from_secs(number("x-ratelimit-reset")?);
                    // A second past it: both clocks count whole ones.
                    let left = reset.duration_since(SystemTime::now()).unwrap_or_default();
                    spent.then_some(left + Duration::from_secs(1))
                })
                .map(|again| again.min(AN_HOUR));
        }
        told
    }

    fn repo_path(&self) -> String {
        format!("/repos/{}/{}", self.place.owner, self.place.repo)
    }

    /// The release page of `tag` as the forge describes it.
    fn page_of(&self, tag: &str) -> Result<Option<serde_json::Value>, Unanswered> {
        self.get(&format!("{}/releases/tags/{tag}", self.repo_path()))
    }

    fn asset_url(&self, id: u64) -> String {
        format!(
            "{}{}/releases/assets/{id}",
            self.place.api(),
            self.repo_path()
        )
    }

    /// Takes the file `id`, called `name`, off its release page.
    fn drop_asset(&self, id: u64, name: &str) -> Result<(), Unanswered> {
        let label = self.place.provider.label();
        let answer = self
            .headed(self.agent.delete(self.asset_url(id)), "application/json")
            .call()
            .map_err(|e| Unanswered::from_client(&format!("{label} did not answer"), &e))?;
        match answer.status().as_u16() {
            // Gone already is as good.
            200..=299 | 404 => Ok(()),
            _ => Err(self.refused(&answer, &format!("taking the old {name} away"))),
        }
    }

    /// Whether GitHub gave the job `id` up for want of a machine: it says so
    /// in a note on the job and nowhere else.
    fn had_no_machine(&self, id: u64) -> Result<bool, Unanswered> {
        let notes = self.get(&format!("{}/check-runs/{id}/annotations", self.repo_path()))?;
        Ok(notes
            .as_ref()
            .and_then(|n| n.as_array())
            .into_iter()
            .flatten()
            .any(|note| text(note, "message").contains(job::NO_MACHINE)))
    }
}

impl Forge for Http {
    fn runs(&self, sha: &str) -> Result<Vec<Run>, Unanswered> {
        let path = match self.place.provider {
            Provider::Github => format!(
                "{}/actions/runs?head_sha={sha}&per_page=100",
                self.repo_path()
            ),
            Provider::Forgejo => {
                format!("{}/actions/runs?head_sha={sha}&limit=50", self.repo_path())
            }
        };
        let body = self.get(&path)?.ok_or_else(|| {
            Unanswered::refusal(format!(
                "{} does not show the runs of {}/{}: is it there, and can the token read it?",
                self.place.provider.label(),
                self.place.owner,
                self.place.repo
            ))
        })?;
        let runs = match self.place.provider {
            Provider::Github => github_runs(&body),
            Provider::Forgejo => forgejo_runs(&body, sha),
        };
        Ok(newest(runs))
    }

    fn bad_jobs(&self, run: &Run) -> Result<Vec<Job>, Unanswered> {
        if self.place.provider != Provider::Github {
            return Ok(Vec::new());
        }
        let mut bad = Vec::new();
        // A matrix can pass a hundred jobs, and a page holds no more.
        for page in 1.. {
            let path = format!(
                "{}/actions/runs/{}/attempts/{}/jobs?per_page=100&page={page}",
                self.repo_path(),
                run.id,
                run.attempt
            );
            let Some(body) = self.get(&path)? else {
                break;
            };
            let jobs = body.get("jobs").and_then(|j| j.as_array());
            let jobs = jobs.map(Vec::as_slice).unwrap_or_default();
            bad.extend(jobs.iter().filter_map(github_job));
            let total = body.get("total_count").and_then(|t| t.as_u64());
            if jobs.is_empty() || page * 100 >= total.unwrap_or_default() {
                break;
            }
        }
        let mut out = Vec::new();
        for (mut job, had_machine) in bad {
            if job.state == State::Cancelled && !had_machine && self.had_no_machine(job.id)? {
                job.state = State::Dropped;
            }
            out.push(job);
        }
        Ok(out)
    }

    fn newest_of(&self, run: &Run) -> Result<Option<Run>, Unanswered> {
        let (Provider::Github, Some(reference)) = (self.place.provider, &run.reference) else {
            return Ok(None);
        };
        let path = format!(
            "{}/actions/workflows/{}/runs?branch={}&event={}&per_page=1",
            self.repo_path(),
            run.workflow,
            in_query(reference),
            in_query(&run.event)
        );
        let Some(body) = self.get(&path)? else {
            return Ok(None);
        };
        Ok(github_runs(&body)
            .into_iter()
            .next()
            .map(|(_, mut newest)| {
                newest.newer_commit = body
                    .pointer("/workflow_runs/0/head_sha")
                    .and_then(|sha| sha.as_str())
                    .map(str::to_owned);
                newest
            }))
    }

    fn workflows(&self) -> Result<Option<Vec<String>>, Unanswered> {
        if self.place.provider != Provider::Github {
            return Ok(None);
        }
        let path = format!("{}/actions/workflows?per_page=100", self.repo_path());
        Ok(self.get(&path)?.map(|body| github_workflows(&body)))
    }

    fn last_runs(&self, workflow: &str, branch: &str) -> Result<Vec<(String, Run)>, Unanswered> {
        if self.place.provider != Provider::Github {
            return Ok(Vec::new());
        }
        let path = format!(
            "{}/actions/workflows/{}/runs?branch={}&per_page=100",
            self.repo_path(),
            in_query(workflow),
            in_query(branch)
        );
        Ok(self
            .get(&path)?
            .map(|body| github_last_runs(&body))
            .unwrap_or_default())
    }

    fn log(&self, job: &Job) -> Result<String, Unanswered> {
        let label = self.place.provider.label();
        if self.place.provider != Provider::Github {
            return Err(Unanswered::refusal(format!("{label} hands out no logs")));
        }
        if self.token.is_none() {
            return Err(Unanswered::refusal(format!(
                "{label} shows a log to nobody without a token"
            )));
        }
        let path = format!("{}/actions/jobs/{}/logs", self.repo_path(), job.id);
        let url = format!("{}{path}", self.place.api());
        let mut response = self
            .request(&url, "application/vnd.github+json")
            .call()
            .map_err(|e| Unanswered::from_client(&format!("{label} did not send the log"), &e))?;
        if response.status().as_u16() != 200 {
            return Err(self.refused(&response, &path));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(1 << 26)
            .read_to_vec()
            .map_err(|e| Unanswered::from_client(&format!("{label} broke off the log"), &e))?;
        // What a program printed need not be text.
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn rerun(&self, run: &Run) -> Result<(), Unanswered> {
        let label = self.place.provider.label();
        if self.place.provider != Provider::Github {
            return Err(Unanswered::refusal(format!(
                "{label} starts no run again over its API: do it at {}",
                run.url
            )));
        }
        if self.token.is_none() {
            return Err(Unanswered::refusal(format!(
                "{label} starts nothing without a token"
            )));
        }
        let url = format!(
            "{}{}/actions/runs/{}/rerun-failed-jobs",
            self.place.api(),
            self.repo_path(),
            run.id
        );
        let response = self
            .headed(self.agent.post(&url), "application/json")
            .send_empty()
            .map_err(|e| Unanswered::from_client(&format!("{label} did not answer"), &e))?;
        match response.status().as_u16() {
            200..=299 => Ok(()),
            _ => Err(self.refused(&response, &format!("starting {} again", run.workflow))),
        }
    }

    fn page(&self, tag: &str) -> Result<Option<Page>, Unanswered> {
        Ok(self.page_of(tag)?.map(|body| Page {
            draft: flag(&body, "draft"),
            prerelease: flag(&body, "prerelease"),
            assets: body
                .get("assets")
                .and_then(|a| a.as_array())
                .into_iter()
                .flatten()
                .filter_map(|a| a.get("name").and_then(|n| n.as_str()).map(str::to_owned))
                .collect(),
            url: text(&body, "html_url"),
        }))
    }

    fn download(&self, tag: &str, asset: &str) -> Result<Vec<u8>, Unanswered> {
        let body = self
            .page_of(tag)?
            .ok_or_else(|| Unanswered::refusal(format!("{tag} has no release page")))?;
        let found = body
            .get("assets")
            .and_then(|a| a.as_array())
            .into_iter()
            .flatten()
            .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(asset))
            .ok_or_else(|| {
                Unanswered::refusal(format!("the release page of {tag} has no {asset}"))
            })?;
        // GitHub serves an asset's bytes from its API address with this
        // Accept header, a private repository's included, and redirects to
        // its storage - where the token is not sent along. Forgejo serves
        // them from the download address.
        let (url, accept) = match self.place.provider {
            Provider::Github => (text(found, "url"), "application/octet-stream"),
            Provider::Forgejo => (text(found, "browser_download_url"), "*/*"),
        };
        let label = self.place.provider.label();
        let mut response = self
            .request(&url, accept)
            .config()
            .timeout_global(Some(Duration::from_secs(10 * 60)))
            .build()
            .call()
            .map_err(|e| Unanswered::from_client(&format!("{label} did not send {asset}"), &e))?;
        if response.status().as_u16() != 200 {
            return Err(self.refused(&response, asset));
        }
        response
            .body_mut()
            .with_config()
            .limit(1 << 30)
            .read_to_vec()
            .map_err(|e| Unanswered::from_client(&format!("{label} broke off sending {asset}"), &e))
    }

    fn pace(&self) -> Pace {
        Pace::for_forge(self.has_token())
    }

    fn notes(&self, tag: &str) -> Result<Option<String>, Unanswered> {
        Ok(self.page_of(tag)?.map(|body| text(&body, "body")))
    }

    fn set_notes(&self, tag: &str, notes: &str) -> Result<(), Unanswered> {
        let label = self.place.provider.label();
        if self.token.is_none() {
            return Err(Unanswered::refusal(format!(
                "{label} takes no anonymous write; give it a token"
            )));
        }
        let page = self
            .page_of(tag)?
            .ok_or_else(|| Unanswered::refusal(format!("{tag} has no release page")))?;
        let id = page
            .get("id")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| {
                Unanswered::refusal(format!("{label} names no id for the release page of {tag}"))
            })?;
        let url = format!("{}{}/releases/{id}", self.place.api(), self.repo_path());
        let answer = self
            .headed(self.agent.patch(&url), "application/json")
            .send_json(serde_json::json!({ "body": notes }))
            .map_err(|e| Unanswered::from_client(&format!("{label} did not answer"), &e))?;
        match answer.status().as_u16() {
            200 => Ok(()),
            code @ (401 | 403 | 404) => Err(Unanswered::refusal(format!(
                "{label} refused to write the notes of {tag} ({code}): can the token write releases?"
            ))),
            _ => Err(self.refused(&answer, &format!("the notes of {tag}"))),
        }
    }

    fn drop_drafts(&self, tag: &str) -> Result<usize, Unanswered> {
        let label = self.place.provider.label();
        if self.token.is_none() {
            return Err(Unanswered::refusal(format!(
                "{label} shows a draft to nobody without a token"
            )));
        }
        // A draft answers to no tag: it is found in the list.
        let list = self
            .get(&format!(
                "{}/releases?per_page=100&limit=50",
                self.repo_path()
            ))?
            .unwrap_or_default();
        let mut dropped = 0;
        for id in drafts_for(&list, tag) {
            let url = format!("{}{}/releases/{id}", self.place.api(), self.repo_path());
            let answer = self
                .headed(self.agent.delete(&url), "application/json")
                .call()
                .map_err(|e| Unanswered::from_client(&format!("{label} did not answer"), &e))?;
            match answer.status().as_u16() {
                // Gone already is as good.
                200..=299 | 404 => dropped += 1,
                _ => return Err(self.refused(&answer, &format!("deleting the draft of {tag}"))),
            }
        }
        Ok(dropped)
    }

    fn releases(&self) -> Result<Vec<Listed>, Unanswered> {
        let list = self
            .get(&format!(
                "{}/releases?per_page=100&limit=50",
                self.repo_path()
            ))?
            .unwrap_or_default();
        Ok(list
            .as_array()
            .into_iter()
            .flatten()
            .map(|release| Listed {
                tag: text(release, "tag_name"),
                draft: flag(release, "draft"),
                prerelease: flag(release, "prerelease"),
                url: text(release, "html_url"),
            })
            .collect())
    }

    fn attach(&self, tag: &str, name: &str, bytes: &[u8]) -> Result<(), Unanswered> {
        let label = self.place.provider.label();
        if self.place.provider != Provider::Github {
            return Err(Unanswered::refusal(format!(
                "furca puts files on a release page of GitHub only; put {name} on the page of {tag} by hand"
            )));
        }
        if self.token.is_none() {
            return Err(Unanswered::refusal(format!(
                "{label} takes no anonymous write; give it a token"
            )));
        }
        let page = self
            .page_of(tag)?
            .ok_or_else(|| Unanswered::refusal(format!("{tag} has no release page")))?;
        // The address of a page's uploads, less the template of its question:
        // `https://uploads.github.com/.../assets{?name,label}`.
        let upload = text(&page, "upload_url");
        let upload = upload.split('{').next().unwrap_or_default();
        // Two files of one name cannot be, and between taking the old one away
        // and a new one coming in whole there would be none: the new one comes
        // in beside it and takes its name at the end.
        let beside = format!("next-{name}");
        for old in assets_called(&page, &beside) {
            self.drop_asset(old, &beside)?;
        }
        let answer = self
            .headed(
                self.agent.post(format!("{upload}?name={beside}")),
                "application/json",
            )
            .header("Content-Type", "application/octet-stream")
            .send(bytes)
            .map_err(|e| Unanswered::from_client(&format!("{label} did not answer"), &e))?;
        let mut answer = match answer.status().as_u16() {
            201 => answer,
            code @ (401 | 403 | 404) => {
                return Err(Unanswered::refusal(format!(
                    "{label} refused to put {name} on the page of {tag} ({code}): can the token write releases?"
                )));
            }
            _ => return Err(self.refused(&answer, &format!("{name} on the page of {tag}"))),
        };
        let sent: serde_json::Value = answer
            .body_mut()
            .read_json()
            .map_err(|e| Unanswered::passing(format!("{label} sent what is not JSON: {e}")))?;
        let id = sent
            .get("id")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| Unanswered::refusal(format!("{label} names no id for {name}")))?;
        for old in assets_called(&page, name) {
            self.drop_asset(old, name)?;
        }
        let renamed = self
            .headed(self.agent.patch(self.asset_url(id)), "application/json")
            .send_json(serde_json::json!({ "name": name }))
            .map_err(|e| Unanswered::from_client(&format!("{label} did not answer"), &e))?;
        match renamed.status().as_u16() {
            200 => Ok(()),
            _ => Err(self.refused(&renamed, &format!("naming {name} on the page of {tag}"))),
        }
    }

    fn actions_url(&self) -> String {
        format!(
            "{}/{}/{}/actions",
            self.place.web, self.place.owner, self.place.repo
        )
    }

    fn page_url(&self, tag: &str) -> String {
        format!(
            "{}/{}/{}/releases/tag/{tag}",
            self.place.web, self.place.owner, self.place.repo
        )
    }

    fn asset_url(&self, tag: &str, name: &str) -> String {
        format!(
            "{}/{}/{}/releases/download/{tag}/{name}",
            self.place.web, self.place.owner, self.place.repo
        )
    }
}

fn flag(value: &serde_json::Value, key: &str) -> bool {
    value.get(key).and_then(|v| v.as_bool()) == Some(true)
}

/// The ids of the files called `name` on a release page.
fn assets_called(page: &serde_json::Value, name: &str) -> Vec<u64> {
    page.get("assets")
        .and_then(|a| a.as_array())
        .into_iter()
        .flatten()
        .filter(|asset| text(asset, "name") == name)
        .filter_map(|asset| asset.get("id")?.as_u64())
        .collect()
}

/// `value` as it stands in a query: a branch may be called `fix/a+b#1`.
fn in_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn text(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned()
}

/// The ids of the drafts laid out for `tag`, in a list of releases.
fn drafts_for(list: &serde_json::Value, tag: &str) -> Vec<u64> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|release| text(release, "tag_name") == tag && flag(release, "draft"))
        .filter_map(|release| release.get("id")?.as_u64())
        .collect()
}

/// A job of GitHub's `jobs`, if it ended badly, and whether a machine ever
/// took it up.
fn github_job(job: &serde_json::Value) -> Option<(Job, bool)> {
    let state = match job.get("conclusion").and_then(|c| c.as_str())? {
        "success" | "skipped" | "neutral" => return None,
        "cancelled" => State::Cancelled,
        _ => State::Failure,
    };
    let step = job
        .get("steps")
        .and_then(|s| s.as_array())
        .into_iter()
        .flatten()
        .find(|step| text(step, "conclusion") == "failure")
        .map(|step| text(step, "name"));
    Some((
        Job {
            id: job.get("id").and_then(|i| i.as_u64()).unwrap_or_default(),
            name: text(job, "name"),
            state,
            step,
            url: text(job, "html_url"),
            log: Vec::new(),
            queued: text(job, "created_at"),
            ended: text(job, "completed_at"),
        },
        !text(job, "runner_name").is_empty(),
    ))
}

/// `workflow_runs` of GitHub's `actions/runs`. A re-run keeps its id and
/// moves its attempt on; the state is the latest attempt's.
fn github_runs(body: &serde_json::Value) -> Vec<(String, Run)> {
    let mut out = Vec::new();
    for run in body
        .get("workflow_runs")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
    {
        let path = text(run, "path");
        let workflow = path.rsplit('/').next().unwrap_or(&path).to_owned();
        // A dynamic workflow (`dynamic/...`) has an `@` and a ref in its path.
        let workflow = workflow.split('@').next().unwrap_or_default().to_owned();
        let state = match run.get("status").and_then(|s| s.as_str()) {
            Some("completed") => match run.get("conclusion").and_then(|c| c.as_str()) {
                Some("success") => State::Success,
                Some("skipped" | "neutral") => State::Skipped,
                Some("cancelled") => State::Cancelled,
                _ => State::Failure,
            },
            _ => State::Pending,
        };
        out.push((
            text(run, "created_at"),
            Run {
                id: run.get("id").and_then(|i| i.as_u64()).unwrap_or_default(),
                attempt: run.get("run_attempt").and_then(|a| a.as_u64()).unwrap_or(1),
                workflow,
                name: text(run, "name"),
                event: text(run, "event"),
                reference: run
                    .get("head_branch")
                    .and_then(|b| b.as_str())
                    .map(str::to_owned),
                state,
                url: text(run, "html_url"),
                newer_commit: None,
            },
        ));
    }
    out
}

/// The runs of `body` as GitHub orders them, the newest first, each with its
/// commit.
fn github_last_runs(body: &serde_json::Value) -> Vec<(String, Run)> {
    let commits = body
        .get("workflow_runs")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
        .map(|run| text(run, "head_sha"));
    commits
        .zip(github_runs(body).into_iter().map(|(_, run)| run))
        .collect()
}

/// The file names of the workflows GitHub starts: those nobody switched off,
/// and that it did not itself for want of any activity.
fn github_workflows(body: &serde_json::Value) -> Vec<String> {
    body.get("workflows")
        .and_then(|w| w.as_array())
        .into_iter()
        .flatten()
        .filter(|w| text(w, "state") == "active")
        .filter_map(|w| text(w, "path").rsplit('/').next().map(str::to_owned))
        .collect()
}

/// `workflow_runs` of Forgejo's `actions/runs`. Forgejo keeps one status
/// for both the progress and the outcome.
fn forgejo_runs(body: &serde_json::Value, sha: &str) -> Vec<(String, Run)> {
    let mut out = Vec::new();
    for run in body
        .get("workflow_runs")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
    {
        // An older Forgejo ignores `head_sha`; the filter is ours as well.
        if run.get("commit_sha").and_then(|c| c.as_str()) != Some(sha) {
            continue;
        }
        let state = match run.get("status").and_then(|s| s.as_str()) {
            Some("success") => State::Success,
            Some("skipped") => State::Skipped,
            Some("cancelled") => State::Cancelled,
            Some("failure") => State::Failure,
            _ => State::Pending,
        };
        let workflow = text(run, "workflow_id");
        let reference = run
            .get("prettyref")
            .and_then(|r| r.as_str())
            .map(str::to_owned);
        out.push((
            text(run, "created"),
            Run {
                id: run.get("id").and_then(|i| i.as_u64()).unwrap_or_default(),
                // A run started again is a new one here.
                attempt: 1,
                name: workflow
                    .trim_end_matches(".yml")
                    .trim_end_matches(".yaml")
                    .to_owned(),
                workflow,
                event: text(run, "event"),
                reference,
                state,
                url: text(run, "html_url"),
                newer_commit: None,
            },
        ));
    }
    out
}

/// The newest run of each workflow, event and reference, in workflow order.
fn newest(mut runs: Vec<(String, Run)>) -> Vec<Run> {
    // Timestamps in one format sort as text; the id breaks a tie.
    runs.sort_by(|a, b| (&b.0, b.1.id).cmp(&(&a.0, a.1.id)));
    let mut out: Vec<Run> = Vec::new();
    for (_, run) in runs {
        if !out.iter().any(|seen| {
            seen.workflow == run.workflow
                && seen.event == run.event
                && seen.reference == run.reference
        }) {
            out.push(run);
        }
    }
    out.sort_by(|a, b| (&a.workflow, &a.event).cmp(&(&b.workflow, &b.event)));
    out
}

/// The token for a forge, from the environment; for github.com also from
/// the `gh` CLI when it is signed in.
fn token(provider: Provider, web: &str) -> Option<String> {
    let from_env = |names: &[&str]| {
        names
            .iter()
            .filter_map(|n| std::env::var(n).ok())
            .map(|t| t.trim().to_owned())
            .find(|t| !t.is_empty())
    };
    match provider {
        Provider::Forgejo => from_env(&["FORGEJO_TOKEN"]),
        Provider::Github => from_env(&["GH_TOKEN", "GITHUB_TOKEN"]).or_else(|| {
            if web != "https://github.com" {
                return None;
            }
            let mut gh = Command::new("gh");
            gh.args(["auth", "token"]);
            crate::install::no_window(&mut gh);
            let output = gh.output().ok()?;
            let token = String::from_utf8(output.stdout).ok()?.trim().to_owned();
            (output.status.success() && !token.is_empty()).then_some(token)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_address_names_its_forge() {
        let github = Place::from_url("https://github.com/lacodda/furca.git", None).expect("reads");
        assert_eq!(
            (
                github.provider,
                github.web.as_str(),
                github.owner.as_str(),
                github.repo.as_str()
            ),
            (Provider::Github, "https://github.com", "lacodda", "furca")
        );
        assert_eq!(github.api(), "https://api.github.com");
        assert_eq!(
            Place::from_url("git@github.com:lacodda/furca.git", None),
            Some(github.clone())
        );
        assert_eq!(
            Place::from_url(
                "https://x-access-token:secret@github.com/lacodda/furca",
                None
            ),
            Some(github)
        );

        let forgejo = Place::from_url("http://forge.local:8080/team/app.git", None).expect("reads");
        assert_eq!(
            (forgejo.provider, forgejo.web.as_str(), forgejo.api()),
            (
                Provider::Forgejo,
                "http://forge.local:8080",
                "http://forge.local:8080/api/v1".to_owned()
            )
        );
        let ssh = Place::from_url(
            "ssh://git@forge.local:2222/team/app.git",
            Some(Provider::Forgejo),
        )
        .expect("reads");
        assert_eq!(ssh.web, "https://forge.local");

        assert_eq!(Place::from_url("/srv/git/app.git", None), None);
        assert_eq!(Place::from_url("C:/srv/git/app.git", None), None);
        assert_eq!(
            Place::from_url("C:/srv/git/app.git", Some(Provider::Github)),
            None
        );
        assert_eq!(Place::from_url("https://github.com/lacodda", None), None);
    }

    #[test]
    fn github_runs_read_the_newest_of_each_workflow() {
        let body = serde_json::json!({ "workflow_runs": [
            { "id": 3, "name": "CI", "path": ".github/workflows/ci.yml", "event": "push", "head_branch": "main",
              "status": "completed", "conclusion": "success", "html_url": "u3", "created_at": "2026-10-11T10:05:00Z" },
            { "id": 2, "name": "CI", "path": ".github/workflows/ci.yml", "event": "push", "head_branch": "main",
              "status": "completed", "conclusion": "failure", "html_url": "u2", "created_at": "2026-10-11T10:00:00Z" },
            { "id": 4, "name": "Publish", "path": ".github/workflows/publish.yml", "event": "push", "head_branch": "v1.0.0",
              "status": "in_progress", "conclusion": null, "html_url": "u4", "created_at": "2026-10-11T10:06:00Z" },
            { "id": 5, "name": "Release", "path": ".github/workflows/release.yml", "event": "push", "head_branch": "v1.0.0",
              "status": "completed", "conclusion": "startup_failure", "html_url": "u5", "created_at": "2026-10-11T10:06:00Z" }
        ]});
        let runs = newest(github_runs(&body));
        let seen: Vec<(&str, State)> = runs
            .iter()
            .map(|r| (r.workflow.as_str(), r.state))
            .collect();
        assert_eq!(
            seen,
            [
                ("ci.yml", State::Success),
                ("publish.yml", State::Pending),
                ("release.yml", State::Failure)
            ]
        );
        assert_eq!(runs[1].reference.as_deref(), Some("v1.0.0"));
    }

    #[test]
    fn github_says_which_workflows_it_starts_and_where_each_last_ran() {
        let body = serde_json::json!({ "total_count": 3, "workflows": [
            { "id": 1, "name": "CI", "path": ".github/workflows/ci.yml", "state": "active" },
            { "id": 2, "name": "Old", "path": ".github/workflows/old.yml", "state": "disabled_manually" },
            { "id": 3, "name": "Night", "path": ".github/workflows/night.yml", "state": "disabled_inactivity" }
        ]});
        assert_eq!(github_workflows(&body), ["ci.yml"]);

        let body = serde_json::json!({ "workflow_runs": [
            { "id": 3, "path": ".github/workflows/ci.yml", "event": "schedule", "head_branch": "main", "head_sha": "ccc",
              "status": "queued", "conclusion": null },
            { "id": 2, "path": ".github/workflows/ci.yml", "event": "push", "head_branch": "main", "head_sha": "bbb",
              "status": "completed", "conclusion": "failure" }
        ]});
        let last: Vec<(String, State)> = github_last_runs(&body)
            .into_iter()
            .map(|(commit, run)| (commit, run.state))
            .collect();
        assert_eq!(
            last,
            [
                ("ccc".to_owned(), State::Pending),
                ("bbb".to_owned(), State::Failure)
            ]
        );
    }

    #[test]
    fn forgejo_runs_read_one_status_for_progress_and_outcome() {
        let body = serde_json::json!({ "total_count": 3, "workflow_runs": [
            { "id": 7, "workflow_id": "ci.yml", "event": "push", "prettyref": "main", "commit_sha": "abc",
              "status": "running", "html_url": "f7", "created": "2026-10-11T10:00:00Z" },
            { "id": 8, "workflow_id": "publish.yml", "event": "push", "prettyref": "v1.0.0", "commit_sha": "abc",
              "status": "success", "html_url": "f8", "created": "2026-10-11T10:01:00Z" },
            { "id": 9, "workflow_id": "ci.yml", "event": "push", "prettyref": "main", "commit_sha": "other",
              "status": "failure", "html_url": "f9", "created": "2026-10-11T10:02:00Z" }
        ]});
        let runs = newest(forgejo_runs(&body, "abc"));
        let seen: Vec<(&str, State)> = runs
            .iter()
            .map(|r| (r.workflow.as_str(), r.state))
            .collect();
        assert_eq!(
            seen,
            [("ci.yml", State::Pending), ("publish.yml", State::Success)]
        );
        assert_eq!(runs[0].name, "ci");
    }

    #[test]
    fn a_branch_is_written_into_a_query_as_it_is_called() {
        assert_eq!(in_query("main"), "main");
        assert_eq!(in_query("fix/a+b#1 & c"), "fix/a%2Bb%231%20%26%20c");
    }

    #[test]
    fn a_github_job_is_read_for_how_it_ended_and_at_which_step() {
        let failed = serde_json::json!({
            "id": 11, "name": "ubuntu-latest", "status": "completed", "conclusion": "failure",
            "runner_name": "GitHub Actions 1", "html_url": "j11",
            "created_at": "2026-10-11T10:00:00Z", "completed_at": "2026-10-11T10:05:00Z",
            "steps": [
                { "name": "Set up job", "number": 1, "conclusion": "success" },
                { "name": "Test", "number": 2, "conclusion": "failure" },
                { "name": "Pack", "number": 3, "conclusion": "skipped" }
            ]
        });
        let (job, had_machine) = github_job(&failed).expect("it ended badly");
        assert_eq!(
            (job.id, job.state, job.step.as_deref(), had_machine),
            (11, State::Failure, Some("Test"), true)
        );
        assert_eq!(job.ended, "2026-10-11T10:05:00Z");

        let given_up = serde_json::json!({
            "id": 12, "name": "macos-latest", "conclusion": "cancelled", "runner_name": "", "steps": []
        });
        let (job, had_machine) = github_job(&given_up).expect("it ended badly");
        assert_eq!(
            (job.state, job.step, had_machine),
            (State::Cancelled, None, false)
        );

        for fine in ["success", "skipped"] {
            assert!(github_job(&serde_json::json!({ "id": 13, "conclusion": fine })).is_none());
        }
        assert!(
            github_job(&serde_json::json!({ "id": 14, "conclusion": null })).is_none(),
            "still running"
        );
    }

    fn answered(token: Option<&str>, status: u16, headers: &[(&str, &str)]) -> Unanswered {
        let place = Place::from_url("https://forge.example/acme/app", Some(Provider::Github));
        let mut http = Http::new(place.expect("reads"));
        http.token = token.map(str::to_owned);
        let mut response = ureq::http::Response::builder().status(status);
        for (name, value) in headers {
            response = response.header(*name, *value);
        }
        http.refused(&response.body(()).expect("a response"), "/runs")
    }

    #[test]
    fn a_forge_that_is_down_or_busy_is_told_from_one_that_refuses() {
        assert!(answered(Some("t"), 502, &[]).passing);
        assert!(answered(Some("t"), 429, &[]).passing);
        assert!(!answered(Some("t"), 401, &[]).passing);
        let refused = answered(Some("t"), 403, &[("x-ratelimit-remaining", "41")]);
        assert_eq!(
            refused,
            Unanswered::refusal("GitHub answered 403 for /runs")
        );

        let busy = answered(Some("t"), 403, &[("retry-after", "90")]);
        assert!(busy.passing);
        assert_eq!(busy.again_in, Some(Duration::from_secs(90)));

        // The hour's questions are spent: the forge says when it begins anew.
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("after 1970")
            .as_secs();
        let reset = |at: u64| {
            answered(
                None,
                403,
                &[
                    ("x-ratelimit-remaining", "0"),
                    ("x-ratelimit-reset", &at.to_string()),
                ],
            )
        };
        let spent = reset(now + 600);
        assert!(spent.passing && spent.why.ends_with("give it a token"));
        let again = spent.again_in.expect("it said when").as_secs();
        assert!((590..=601).contains(&again), "{again}");
        assert_eq!(
            reset(now + 90_000).again_in,
            Some(AN_HOUR),
            "no clock is trusted for a day"
        );
    }
}
