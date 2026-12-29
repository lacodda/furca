//! The list of update channels: which version each kind of user is offered
//! now. A line of stable releases with early builds of the next major version
//! beside it has two kinds - whoever takes finished versions, and whoever
//! asked for the early ones - and an installed product must learn what is new
//! for its own kind without reading every release of the project.
//!
//! The list is one small file, [`CHANNELS`], on the page of the latest stable
//! release, so it has one address that never changes:
//! `<repository>/releases/latest/download/channels.json`. It is made anew from
//! the releases that are out each time one goes out, and never edited, so it
//! cannot drift from them (ADR 0031).

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::hosting::Forge;
use crate::plan::{Check, Release, Status};
use crate::version;

/// The file's name on the release page.
pub const CHANNELS: &str = "channels.json";

/// The shape of the file; a product that knows another one leaves it alone.
const FORMAT: u32 = 1;

/// A release of a forge's list, page aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub tag: String,
    pub draft: bool,
    /// Marked as an early build.
    pub prerelease: bool,
    /// Where a person sees it.
    pub url: String,
}

/// What each channel offers now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channels {
    pub format: u32,
    pub project: String,
    pub channels: Offers,
}

/// The two channels. One with nothing out yet is left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offers {
    /// The newest finished version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable: Option<Offer>,
    /// The newest version of either kind: an early build until the version it
    /// leads to is out, and that one from then on, so that nobody is left on
    /// an early build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<Offer>,
}

/// A version a channel offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub version: Version,
    pub tag: String,
    /// Its release page.
    pub page: String,
}

impl Channels {
    /// The list of `project` as `releases` have it. `with` is a release that
    /// is about to be out: its page is still a draft, and the list goes onto
    /// it before it is not.
    fn of(project: &str, releases: &[Listed], with: Option<Listed>) -> Channels {
        let mut offers = Offers::default();
        for release in releases
            .iter()
            .filter(|release| !release.draft)
            .chain(&with)
        {
            let Some(version) = version::from_tag(&release.tag) else {
                continue;
            };
            // Either sign is enough: what is marked early by hand is no
            // finished version, whatever its number says.
            let early = release.prerelease || version::is_early(&version);
            let newer = |held: &Option<Offer>| held.as_ref().is_none_or(|h| version > h.version);
            let offer = Offer {
                version: version.clone(),
                tag: release.tag.clone(),
                page: release.url.clone(),
            };
            if !early && newer(&offers.stable) {
                offers.stable = Some(offer.clone());
            }
            if newer(&offers.alpha) {
                offers.alpha = Some(offer);
            }
        }
        Channels {
            format: FORMAT,
            project: project.to_owned(),
            channels: offers,
        }
    }

    /// The file's text.
    pub fn text(&self) -> String {
        // A struct of strings and numbers always serializes.
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    /// The channels in a line: `stable 1.4.0, alpha 2.0.0-alpha.3`.
    pub fn line(&self) -> String {
        let named = [
            ("stable", &self.channels.stable),
            ("alpha", &self.channels.alpha),
        ]
        .into_iter()
        .filter_map(|(name, offer)| Some(format!("{name} {}", offer.as_ref()?.version)))
        .collect::<Vec<_>>();
        if named.is_empty() {
            "nothing is out".to_owned()
        } else {
            named.join(", ")
        }
    }
}

/// What came of putting the list out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutOut {
    pub channels: Channels,
    /// The release whose page carries the list; `None` before the first
    /// stable one.
    pub on: Option<String>,
    /// The page carried the same list already.
    pub same: bool,
}

impl Release {
    /// What each channel offers, by the releases that are out - and by `tag`,
    /// when the caller is about to put it out.
    pub fn channels(&self, forge: &dyn Forge, tag: Option<&str>) -> Result<Channels, Error> {
        let with = match tag {
            Some(tag) => {
                let version = version::from_tag(tag).ok_or_else(|| {
                    Error::Config(vec![format!("`{tag}` is not a release tag (vX.Y.Z)")])
                })?;
                Some(Listed {
                    tag: tag.to_owned(),
                    draft: false,
                    prerelease: version::is_early(&version),
                    url: forge.page_url(tag),
                })
            }
            None => None,
        };
        Ok(Channels::of(
            &self.config.project.name,
            &forge.releases()?,
            with,
        ))
    }

    /// Puts the list on the page of the latest stable release, unless it
    /// carries it already.
    pub fn publish_channels(&self, forge: &dyn Forge) -> Result<PutOut, Error> {
        let channels = self.channels(forge, None)?;
        let Some(on) = channels.channels.stable.as_ref().map(|s| s.tag.clone()) else {
            return Ok(PutOut {
                channels,
                on: None,
                same: false,
            });
        };
        let same = published(forge, &on)?.as_ref() == Some(&channels);
        if !same {
            forge.attach(&on, CHANNELS, channels.text().as_bytes())?;
        }
        Ok(PutOut {
            channels,
            on: Some(on),
            same,
        })
    }

    /// Whether the list an installed product reads says what is out.
    pub(crate) fn channels_check(&self, forge: &dyn Forge) -> Option<Check> {
        if !self.config.page.as_ref()?.lists_channels() {
            return None;
        }
        let answer = self.channels(forge, None).and_then(|channels| {
            let read = match &channels.channels.stable {
                Some(stable) => published(forge, &stable.tag)?,
                None => None,
            };
            Ok((channels, read))
        });
        let (status, summary, details) = match answer {
            Err(error) => (Status::Fail, error.to_string(), Vec::new()),
            Ok((channels, _)) if channels.channels.stable.is_none() => (
                Status::Warn,
                format!("{CHANNELS} waits for the first stable release"),
                Vec::new(),
            ),
            Ok((channels, Some(read))) if read == channels => {
                (Status::Pass, channels.line(), Vec::new())
            }
            Ok((channels, read)) => (
                Status::Fail,
                match read {
                    Some(read) => format!("{CHANNELS} says {}", read.line()),
                    None => format!("the latest stable release has no {CHANNELS} furca can read"),
                },
                vec![
                    format!("what is out: {}", channels.line()),
                    "`furca release channels --publish` puts it right".to_owned(),
                ],
            ),
        };
        Some(Check {
            name: "channels",
            status,
            summary,
            details,
        })
    }
}

/// The list on the page of `tag`; `None` when there is none, or it is not one
/// furca writes.
fn published(forge: &dyn Forge, tag: &str) -> Result<Option<Channels>, Error> {
    let listed = forge
        .page(tag)?
        .is_some_and(|page| page.assets.iter().any(|a| a == CHANNELS));
    if !listed {
        return Ok(None);
    }
    Ok(serde_json::from_slice(&forge.download(tag, CHANNELS)?).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(tag: &str) -> Listed {
        Listed {
            tag: tag.to_owned(),
            draft: false,
            prerelease: tag.contains('-'),
            url: format!("https://forge.example/{tag}"),
        }
    }

    fn line(releases: &[Listed], with: Option<Listed>) -> String {
        Channels::of("demo", releases, with).line()
    }

    #[test]
    fn each_channel_has_the_newest_of_its_own() {
        let releases = [
            out("v1.10.0"),
            out("v2.0.0-alpha.10"),
            out("v2.0.0-alpha.9"),
            out("v1.9.0"),
            out("nightly"),
        ];
        assert_eq!(line(&releases, None), "stable 1.10.0, alpha 2.0.0-alpha.10");
    }

    #[test]
    fn an_early_build_gives_way_to_the_version_it_led_to() {
        let releases = [out("v2.0.0-alpha.3"), out("v1.9.0")];
        assert_eq!(
            line(&releases, Some(out("v2.0.0"))),
            "stable 2.0.0, alpha 2.0.0"
        );
    }

    #[test]
    fn neither_a_draft_nor_what_is_marked_early_is_a_stable_version() {
        let draft = Listed {
            draft: true,
            ..out("v1.2.0")
        };
        let held = Listed {
            prerelease: true,
            ..out("v1.1.0")
        };
        assert_eq!(
            line(&[draft, held, out("v1.0.0")], None),
            "stable 1.0.0, alpha 1.1.0"
        );
        assert_eq!(line(&[], None), "nothing is out");
    }

    #[test]
    fn the_file_reads_back_and_leaves_out_an_empty_channel() {
        let early = Channels::of("demo", &[out("v1.0.0-alpha.1")], None);
        let text = early.text();
        assert!(!text.contains("stable"), "{text}");
        assert_eq!(
            serde_json::from_str::<Channels>(&text).expect("it reads"),
            early
        );
    }
}
