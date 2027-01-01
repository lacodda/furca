//! What the releases say: which version a channel offers now, what it brings,
//! and for which systems.

use std::time::Duration;

use semver::Version;
use serde::Serialize;
use serde_json::Value;

use crate::{Channel, Problem, innermost, is_newer};

/// The file of a release that says what it brings.
const FEED: &str = "latest.json";

/// The file of the latest stable release that says what each channel offers.
const CHANNELS: &str = "channels.json";

/// How long an answer about the newest release is waited for.
const PATIENCE: Duration = Duration::from_secs(15);

/// A release, as its [`FEED`] says it.
#[derive(Debug, Clone)]
pub(crate) struct Release {
    pub(crate) version: String,
    notes: String,
    /// The whole file: the installer is taken from it.
    pub(crate) raw: Value,
}

impl Release {
    fn read(text: &str) -> Option<Self> {
        let raw: Value = serde_json::from_str(text).ok()?;
        let version = raw.get("version")?.as_str()?.trim_start_matches('v');
        Version::parse(version).ok()?;
        Some(Self {
            version: version.to_owned(),
            notes: raw
                .get("notes")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            raw,
        })
    }

    /// What is new in it for somebody who has `current`: every version on the
    /// way, newest first.
    pub(crate) fn news(&self, current: &str) -> Vec<Section> {
        let mut sections = since(&self.notes, current);
        if sections.is_empty() {
            // Words that are no changelog are shown as they are.
            sections.push(Section {
                version: self.version.clone(),
                released: None,
                notes: self.notes.trim().to_owned(),
            });
        }
        sections
    }

    /// Whether it was built for `system`. An early build may be out for some
    /// systems only.
    fn comes_to(&self, system: &str) -> bool {
        self.raw
            .get("platforms")
            .is_some_and(|platforms| platforms.get(system).is_some())
    }
}

/// One version of the changelog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "UpdateSection"))]
pub struct Section {
    pub version: String,
    /// The day it came out, as written: `2027-01-14`.
    pub released: Option<String>,
    /// What it brings, in markdown.
    pub notes: String,
}

/// A version's heading in the changelog, `## [x.y.z] - 2027-01-14`: the version
/// and the day.
fn heading(line: &str) -> Option<(&str, Option<&str>)> {
    let (version, rest) = line.strip_prefix("## [")?.split_once(']')?;
    let day = rest.trim().trim_start_matches('-').trim();
    Some((version, (!day.is_empty()).then_some(day)))
}

/// What came out after `current`, in the changelog's order.
///
/// After, and not above in number: the changelog is written newest first, so
/// what is new is what stands over this version's own section. Two lines come
/// out side by side - 1.2.0 after 2.0.0-alpha.3 - and the numbers would hide
/// the one. They decide only where this version has no section: it lies further
/// back than the notes reach, or was never released.
fn since(changelog: &str, current: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for line in changelog.lines() {
        if let Some((version, day)) = heading(line) {
            sections.push(Section {
                version: version.to_owned(),
                released: day.map(str::to_owned),
                notes: String::new(),
            });
        } else if let Some(section) = sections.last_mut() {
            section.notes.push_str(line);
            section.notes.push('\n');
        }
    }
    match sections
        .iter()
        .position(|section| section.version == current)
    {
        Some(own) => sections.truncate(own),
        None => sections.retain(|section| is_newer(&section.version, current)),
    }
    for section in &mut sections {
        section.notes = section.notes.trim().to_owned();
    }
    sections
}

fn client(program: &str) -> Result<reqwest::Client, Problem> {
    // rustls comes without a provider, and one is chosen for the whole program:
    // this is the updater's own choice, made earlier. An error means that it is
    // made already.
    #[expect(
        deprecated,
        reason = "the one the updater brings; another would be a second TLS in the program"
    )]
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .user_agent(program)
        .timeout(PATIENCE)
        .build()
        .map_err(|cause| Problem::NoAnswer(innermost(&cause)))
}

/// The text at `address`; none when nothing is there.
async fn read(client: &reqwest::Client, address: &str) -> Result<Option<String>, Problem> {
    let no_answer = |cause: reqwest::Error| Problem::NoAnswer(innermost(&cause));
    let answer = client.get(address).send().await.map_err(no_answer)?;
    if answer.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let answer = answer.error_for_status().map_err(no_answer)?;
    answer.text().await.map(Some).map_err(no_answer)
}

/// The version the alpha channel offers, by the list of channels.
fn offered_to_alpha(channels: &str) -> Option<String> {
    let channels: Value = serde_json::from_str(channels).ok()?;
    let version = channels.get("channels")?.get("alpha")?.get("version")?;
    // Held to being a number before it becomes part of an address.
    Version::parse(version.as_str()?)
        .ok()
        .map(|version| version.to_string())
}

/// The newest release `channel` offers `system`, whether or not it is newer
/// than this one.
pub(crate) async fn newest(
    program: &str,
    place: &str,
    channel: Channel,
    system: Option<&str>,
) -> Result<Option<Release>, Problem> {
    let client = client(program)?;
    let comes = |release: &Release| system.is_none_or(|system| release.comes_to(system));

    if channel == Channel::Alpha {
        let list = read(&client, &format!("{place}/latest/download/{CHANNELS}")).await?;
        if let Some(version) = list.as_deref().and_then(offered_to_alpha) {
            let feed = read(&client, &format!("{place}/download/v{version}/{FEED}")).await?;
            if let Some(release) = feed.as_deref().and_then(Release::read).filter(comes) {
                return Ok(Some(release));
            }
        }
    }
    let Some(feed) = read(&client, &format!("{place}/latest/download/{FEED}")).await? else {
        return Err(Problem::NoAnswer(
            "the latest release does not say what it brings".into(),
        ));
    };
    Release::read(&feed)
        .map(|release| Some(release).filter(comes))
        .ok_or_else(|| Problem::NoAnswer("the answer was not understood".into()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A file of this text is answered with a refusal.
    const BUSY: &str = "503 Service Unavailable";

    /// Answers as the releases do: a file for a path, and 404 for any other.
    /// Gives back its address and what it was asked.
    fn releases(files: &[(&str, String)]) -> (String, Arc<Mutex<Vec<String>>>) {
        let files: BTreeMap<String, String> = files
            .iter()
            .map(|(path, text)| ((*path).to_owned(), text.clone()))
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let place = format!("http://{}/releases", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                while lines
                    .next()
                    .is_some_and(|line| line.is_ok_and(|line| !line.is_empty()))
                {}
                let path = request.split(' ').nth(1).unwrap();
                let path = path.strip_prefix("/releases/").unwrap_or(path).to_owned();
                let (status, body) = match files.get(&path) {
                    Some(text) if text == BUSY => (BUSY, ""),
                    Some(text) => ("200 OK", text.as_str()),
                    None => ("404 Not Found", ""),
                };
                log.lock().unwrap().push(path);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (place, asked)
    }

    fn feed(version: &str, systems: &[&str]) -> String {
        let platforms: serde_json::Map<String, Value> = systems
            .iter()
            .map(|system| ((*system).to_owned(), serde_json::json!({ "url": "…" })))
            .collect();
        serde_json::json!({ "version": version, "notes": "", "platforms": platforms }).to_string()
    }

    fn channels(alpha: &str) -> String {
        serde_json::json!({
            "format": 1,
            "channels": { "stable": { "version": "1.4.0" }, "alpha": { "version": alpha } }
        })
        .to_string()
    }

    fn found(place: &str, channel: Channel) -> Result<Option<String>, String> {
        tauri::async_runtime::block_on(newest("app", place, channel, Some("windows-x86_64")))
            .map(|release| release.map(|release| release.version))
            .map_err(|problem| problem.to_string())
    }

    const HERE: &[&str] = &["windows-x86_64"];

    #[test]
    fn the_stable_channel_asks_one_address() {
        let (place, asked) = releases(&[
            ("latest/download/latest.json", feed("1.4.0", HERE)),
            ("latest/download/channels.json", channels("2.0.0-alpha.3")),
        ]);
        assert_eq!(
            found(&place, Channel::Stable).unwrap().as_deref(),
            Some("1.4.0")
        );
        assert_eq!(*asked.lock().unwrap(), ["latest/download/latest.json"]);
    }

    #[test]
    fn the_alpha_channel_is_offered_what_the_list_says() {
        let (place, _) = releases(&[
            ("latest/download/latest.json", feed("1.4.0", HERE)),
            ("latest/download/channels.json", channels("2.0.0-alpha.3")),
            (
                "download/v2.0.0-alpha.3/latest.json",
                feed("2.0.0-alpha.3", HERE),
            ),
        ]);
        assert_eq!(
            found(&place, Channel::Alpha).unwrap().as_deref(),
            Some("2.0.0-alpha.3")
        );
    }

    #[test]
    fn an_alpha_that_is_not_there_for_this_system_leaves_the_stable_one() {
        // Built for another system, promised and not yet up, and no list at
        // all: a project with no early builds has none.
        for files in [
            vec![
                ("latest/download/channels.json", channels("2.0.0-alpha.3")),
                (
                    "download/v2.0.0-alpha.3/latest.json",
                    feed("2.0.0-alpha.3", &["darwin-aarch64"]),
                ),
            ],
            vec![("latest/download/channels.json", channels("2.0.0-alpha.3"))],
            // Not a number, and so not an address either.
            vec![("latest/download/channels.json", channels("../../other"))],
            vec![],
        ] {
            let mut files = files;
            files.push(("latest/download/latest.json", feed("1.4.0", HERE)));
            let (place, asked) = releases(&files);
            assert_eq!(
                found(&place, Channel::Alpha).unwrap().as_deref(),
                Some("1.4.0")
            );
            assert!(!asked.lock().unwrap().iter().any(|path| path.contains("..")));
        }
    }

    #[test]
    fn a_release_that_is_not_for_this_system_is_no_release_here() {
        let (place, _) = releases(&[(
            "latest/download/latest.json",
            feed("1.4.0", &["linux-x86_64"]),
        )]);
        assert_eq!(found(&place, Channel::Stable), Ok(None));
    }

    #[test]
    fn no_answer_is_not_the_newest_version() {
        // Nothing listens there, nothing is there, and what is there is not
        // what was asked for: none of them says that this is the newest.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let nobody = format!("http://{}/releases", listener.local_addr().unwrap());
        drop(listener);
        let (empty, _) = releases(&[]);
        let (other, _) = releases(&[("latest/download/latest.json", "<html>".into())]);
        let (busy, _) = releases(&[("latest/download/latest.json", BUSY.into())]);
        let said = found(&busy, Channel::Stable).unwrap_err();
        assert!(said.ends_with(BUSY), "{said}");
        for place in [nobody, empty, other, busy] {
            let said = found(&place, Channel::Stable).unwrap_err();
            assert!(
                said.starts_with("The releases could not be read: "),
                "{said}"
            );
            assert!(!said.contains("http"), "the address is no use here: {said}");
        }
    }

    /// The engine's half and this one are written apart and read each other.
    #[test]
    fn what_furca_writes_of_a_release_is_read_here() {
        let feed = furca_release::Feed {
            version: Version::new(1, 4, 0),
            notes: "## [1.4.0] - 2027-01-14\n\n### Features\n- Four\n\n## [1.3.0]\n\n- Three"
                .into(),
            platforms: BTreeMap::from([(
                HERE[0].to_owned(),
                furca_release::Bundle {
                    signature: "c2lnbmVk".into(),
                    url: "https://example.com/app.exe".into(),
                },
            )]),
        };
        let release = Release::read(&feed.text()).expect("it reads");
        assert!(release.comes_to(HERE[0]) && !release.comes_to("darwin-aarch64"));
        let news = release.news("1.3.0");
        assert_eq!(versions(&news), ["1.4.0"]);
        assert_eq!(news[0].released.as_deref(), Some("2027-01-14"));
        assert_eq!(news[0].notes, "### Features\n- Four");
        // And Tauri's updater takes it as its own.
        let taken: tauri_plugin_updater::RemoteRelease =
            serde_json::from_value(release.raw).expect("it is the updater's shape");
        assert_eq!(taken.version, Version::new(1, 4, 0));
        assert_eq!(taken.signature(HERE[0]).unwrap(), "c2lnbmVk");
    }

    const CHANGELOG: &str = "# Changelog\n\nWords of its own.\n\n\
        ## [2.0.0-alpha.4] - 2027-02-03\n\n### Features\n- Four\n\n\
        ## [1.40.0] - 2027-02-02\n- Forty\n\n\
        ## [2.0.0-alpha.3] - 2027-02-01\n- Three\n\n\
        ## [1.39.0]\n- Known\n";

    fn versions(sections: &[Section]) -> Vec<&str> {
        sections
            .iter()
            .map(|section| section.version.as_str())
            .collect()
    }

    #[test]
    fn what_is_new_is_every_version_since_this_one_in_the_order_they_came() {
        let new = since(CHANGELOG, "2.0.0-alpha.3");
        // A finished version that came out in between, though its number is
        // the smaller.
        assert_eq!(versions(&new), ["2.0.0-alpha.4", "1.40.0"]);
        assert_eq!(new[0].released.as_deref(), Some("2027-02-03"));
        assert_eq!(new[0].notes, "### Features\n- Four");
        assert_eq!(new[1].notes, "- Forty");
        // No day written, no day said.
        assert_eq!(since(CHANGELOG, "1.0.0")[3].released, None);
    }

    #[test]
    fn a_version_the_changelog_does_not_know_goes_by_its_number() {
        assert_eq!(
            versions(&since(CHANGELOG, "1.39.5")),
            ["2.0.0-alpha.4", "1.40.0", "2.0.0-alpha.3"]
        );
        assert!(since(CHANGELOG, "3.0.0").is_empty());
        assert!(since("Mended.", "1.0.0").is_empty());
        // Words that are no changelog are said all the same.
        let plain = Release::read(r#"{ "version": "v1.0.1", "notes": "Mended." }"#).unwrap();
        let news = plain.news("1.0.0");
        assert_eq!(
            (news[0].version.as_str(), news[0].notes.as_str()),
            ("1.0.1", "Mended.")
        );
    }
}
