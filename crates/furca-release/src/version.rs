//! Version numbers: what the commits ask for and which numbers are free.

use semver::Version;
use serde::Serialize;

/// How far a release moves the version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Bump {
    Patch,
    Minor,
    Major,
}

impl Bump {
    /// The version after `from`. Before 1.0 a breaking change moves the
    /// minor number: 0.x is where the API is still allowed to change, and
    /// Cargo already reads 0.2 -> 0.3 as incompatible.
    pub fn apply(self, from: &Version) -> Version {
        match self {
            Bump::Major if from.major > 0 => Version::new(from.major + 1, 0, 0),
            Bump::Major | Bump::Minor => Version::new(from.major, from.minor + 1, 0),
            Bump::Patch => Version::new(from.major, from.minor, from.patch + 1),
        }
    }

    /// The bump that turns `from` into `to`, if `to` is one of the numbers
    /// right after `from`: anything else skips a number or goes backwards.
    pub fn between(from: &Version, to: &Version) -> Option<Bump> {
        let to = Version::new(to.major, to.minor, to.patch);
        if to == Version::new(from.major, from.minor, from.patch + 1) {
            Some(Bump::Patch)
        } else if to == Version::new(from.major, from.minor + 1, 0) {
            Some(Bump::Minor)
        } else if to == Version::new(from.major + 1, 0, 0) {
            Some(Bump::Major)
        } else {
            None
        }
    }

    /// What a release of `to` after `from` means, judged by the numbers:
    /// before 1.0 a minor step already allows a breaking change.
    pub fn covers(self, needed: Bump, from: &Version) -> bool {
        if from.major == 0 && needed == Bump::Major {
            return self >= Bump::Minor;
        }
        self >= needed
    }
}

/// The branch a milestone is built on beside the stable line. What goes out
/// from it is an early build of the next major version, `2.0.0-alpha.3`: for
/// whoever asks for it, in no registry, and never the latest release.
pub const NEXT: &str = "next";

/// Whether `version` is an early build of the one it leads to.
pub fn is_early(version: &Version) -> bool {
    !version.pre.is_empty()
}

/// The version an early build leads to: `2.0.0` for `2.0.0-alpha.3`.
pub fn leads_to(version: &Version) -> Version {
    Version::new(version.major, version.minor, version.patch)
}

/// Which early build of its version `version` is, when it is one of the
/// line's: 3 for `2.0.0-alpha.3`.
fn early_number(version: &Version) -> Option<u64> {
    version.pre.strip_prefix("alpha.")?.parse().ok()
}

/// The newest early build of `milestone` among `taken`.
pub fn last_early<'v>(
    milestone: &Version,
    taken: impl IntoIterator<Item = &'v Version>,
) -> Option<&'v Version> {
    taken
        .into_iter()
        .filter(|v| leads_to(v) == *milestone && early_number(v).is_some())
        .max()
}

/// The early build of `milestone` after `last`.
pub fn next_early(milestone: &Version, last: Option<&Version>) -> Version {
    let number = last.and_then(early_number).unwrap_or(0) + 1;
    let mut version = milestone.clone();
    // Dotted digits and letters are always a pre-release semver reads.
    version.pre = semver::Prerelease::new(&format!("alpha.{number}")).unwrap_or_default();
    version
}

/// The tag a version is released under. The line tags `v` and the number,
/// and nothing else.
pub fn tag(version: &Version) -> String {
    format!("v{version}")
}

/// The version a tag names, if it is a release tag at all.
pub fn from_tag(tag: &str) -> Option<Version> {
    Version::parse(tag.strip_prefix('v')?).ok()
}

/// A version with its build metadata dropped, for comparing what a registry
/// counts as one number.
pub fn plain(version: &Version) -> Version {
    let mut plain = version.clone();
    plain.build = semver::BuildMetadata::EMPTY;
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn before_one_a_breaking_change_moves_the_minor_number() {
        assert_eq!(Bump::Major.apply(&v("0.2.3")), v("0.3.0"));
        assert_eq!(Bump::Major.apply(&v("1.2.3")), v("2.0.0"));
        assert_eq!(Bump::Minor.apply(&v("1.2.3")), v("1.3.0"));
        assert_eq!(Bump::Patch.apply(&v("1.2.3")), v("1.2.4"));
    }

    #[test]
    fn only_the_next_numbers_are_steps() {
        let from = v("0.5.0");
        assert_eq!(Bump::between(&from, &v("0.5.1")), Some(Bump::Patch));
        assert_eq!(Bump::between(&from, &v("0.6.0")), Some(Bump::Minor));
        assert_eq!(Bump::between(&from, &v("1.0.0")), Some(Bump::Major));
        assert_eq!(Bump::between(&from, &v("0.7.0")), None, "a hole");
        assert_eq!(Bump::between(&from, &v("0.5.0")), None, "taken");
        assert_eq!(Bump::between(&from, &v("0.4.0")), None, "backwards");
    }

    #[test]
    fn a_minor_step_covers_a_breaking_change_only_before_one() {
        assert!(Bump::Minor.covers(Bump::Major, &v("0.2.0")));
        assert!(!Bump::Minor.covers(Bump::Major, &v("1.2.0")));
        assert!(!Bump::Patch.covers(Bump::Minor, &v("0.2.0")));
        assert!(Bump::Major.covers(Bump::Patch, &v("1.0.0")));
    }

    #[test]
    fn early_builds_are_counted_by_number_and_for_their_own_version() {
        let taken = [
            v("1.0.0-alpha.7"),
            v("2.0.0-alpha.9"),
            v("2.0.0-alpha.10"),
            v("2.0.0-beta.1"),
            v("1.4.0"),
        ];
        let milestone = v("2.0.0");
        let last = last_early(&milestone, &taken);
        assert_eq!(last, Some(&v("2.0.0-alpha.10")), "10 is after 9");
        assert_eq!(next_early(&milestone, last), v("2.0.0-alpha.11"));
        assert_eq!(last_early(&v("3.0.0"), &taken), None);
        assert_eq!(next_early(&v("3.0.0"), None), v("3.0.0-alpha.1"));
        assert_eq!(leads_to(&v("2.0.0-alpha.3")), milestone);
        assert!(is_early(&v("2.0.0-alpha.3")) && !is_early(&milestone));
    }

    #[test]
    fn only_v_and_a_version_is_a_release_tag() {
        assert_eq!(from_tag("v0.2.0"), Some(v("0.2.0")));
        assert_eq!(from_tag("v1.0.0-rc.1"), Some(v("1.0.0-rc.1")));
        assert_eq!(from_tag("0.2.0"), None);
        assert_eq!(from_tag("release-1"), None);
        assert_eq!(from_tag("v1.2"), None);
    }
}
