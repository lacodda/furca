//! `release.toml`: what a repository releases, where its version is written,
//! what has to pass first and what happens after the tag.
//!
//! The file is the repository's own and public, so it holds nothing private:
//! no machine paths, no stand names, no tokens. Anything that belongs to the
//! owner's machine (which stand a deploy goes to, where the record lives) is
//! asked of the tool that keeps it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// The file every release reads, at the root of the repository.
pub const FILE: &str = "release.toml";

/// A parsed and checked `release.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub project: Project,
    /// What the bump does besides writing the new number.
    #[serde(default)]
    pub bump: Bump,
    pub gate: Gate,
    pub ci: Ci,
    /// What the release publishes, one entry per package per registry.
    #[serde(default)]
    pub package: Vec<Package>,
    /// The files the tag's release page carries.
    pub page: Option<PageAssets>,
    /// How an installed product learns of a release and takes it.
    pub updates: Option<Updates>,
    /// What happens after the publish: the install, the deploy.
    #[serde(default)]
    pub post: Post,
}

/// The files a release page has to carry, by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageAssets {
    /// File names, with `{tag}` and `{version}` filled in for each release:
    /// `furca-{tag}-x86_64-pc-windows-msvc.zip`.
    pub assets: Vec<String>,
}

impl PageAssets {
    /// The names for one release. An early build is held to fewer of them: it
    /// is not built for macOS, whose machines are few and which a stable
    /// release is checked on, and the list of channels is on the page of the
    /// stable release, where an installed product looks.
    pub fn names(&self, tag: &str, version: &semver::Version) -> Vec<String> {
        let early = crate::version::is_early(version);
        self.assets
            .iter()
            .filter(|a| !early || (!for_macos(a) && *a != crate::channels::CHANNELS))
            .map(|a| filled(a, tag, version))
            .collect()
    }

    /// Whether the page of a stable release carries the list of channels.
    pub fn lists_channels(&self) -> bool {
        self.assets.iter().any(|a| a == crate::channels::CHANNELS)
    }
}

/// What an installed product is updated with: `latest.json`, on the page of every
/// release, says where the bundle for its system is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Updates {
    /// The Tauri configuration the product is built with, whose
    /// `plugins.updater.pubkey` the signature of every bundle is held to. While
    /// that is empty the product can check none, and `latest.json` goes out
    /// unsigned.
    pub config: String,
    /// The file that updates each system, by the updater's name for it
    /// (`windows-x86_64`). It is written as `[page] assets` writes it, and has
    /// to be one of them.
    pub bundles: BTreeMap<String, String>,
}

impl Updates {
    /// The file of each system for one release. An early build is not made for
    /// macOS, as its page is not held to those files either.
    pub fn names(&self, tag: &str, version: &semver::Version) -> Vec<(String, String)> {
        let early = crate::version::is_early(version);
        self.bundles
            .iter()
            .filter(|(_, file)| !early || !for_macos(file))
            .map(|(system, file)| (system.clone(), filled(file, tag, version)))
            .collect()
    }

    fn problems(&self, root: &Path, page: Option<&PageAssets>) -> Vec<String> {
        let mut problems = Vec::new();
        if !root.join(&self.config).is_file() {
            problems.push(format!(
                "the `updates.config` `{}` does not exist",
                self.config
            ));
        }
        if self.bundles.is_empty() {
            problems.push("`updates.bundles` names no file".to_owned());
        }
        let on_page = |file: &str| page.is_some_and(|page| page.assets.iter().any(|a| a == file));
        for (system, file) in &self.bundles {
            let known = system.split_once('-').is_some_and(|(os, arch)| {
                matches!(os, "windows" | "linux" | "darwin")
                    && matches!(arch, "x86_64" | "aarch64" | "i686" | "armv7" | "riscv64")
            });
            if !known {
                problems.push(format!(
                    "`updates.bundles` has `{system}`, which is not a system such as `windows-x86_64`"
                ));
            }
            if !on_page(file) {
                problems.push(format!(
                    "`updates.bundles` names `{file}` for {system}, which is not one of `page.assets`"
                ));
            }
        }
        if !on_page(crate::feed::FEED) {
            problems.push(format!(
                "`page.assets` does not list `{}`, which tells an installed product of the release",
                crate::feed::FEED
            ));
        }
        problems
    }
}

/// Whether a release page's file is for macOS, as its name says it.
fn for_macos(asset: &str) -> bool {
    let name = asset.to_ascii_lowercase();
    ["darwin", "macos"].iter().any(|word| name.contains(word))
        || [".dmg", ".app.tar.gz", ".app.zip"]
            .iter()
            .any(|end| name.ends_with(end))
}

/// The systems an installer is for: `install.ps1` is Windows', `install.sh`
/// every other's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum System {
    Windows,
    Unix,
}

/// The system a release page's file is built for, as its name says it: by the
/// target in it, or by a kind of file only one system runs. `None` when the
/// name does not say, as for a checksum or a plain `app.zip`.
fn system_of(asset: &str) -> Option<System> {
    let name = asset.to_ascii_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| name.contains(word));
    let ends = |ends: &[&str]| ends.iter().any(|end| name.ends_with(end));
    if says(&["darwin", "macos", "linux"]) || ends(&[".appimage", ".deb", ".rpm", ".dmg"]) {
        Some(System::Unix)
    } else if says(&["windows"]) || ends(&[".exe", ".msi"]) {
        Some(System::Windows)
    } else {
        None
    }
}

/// Whether `name` asks for anything but the `{tag}` and the `{version}`.
fn has_other_placeholder(name: &str) -> bool {
    name.replace("{tag}", "")
        .replace("{version}", "")
        .contains(['{', '}'])
}

/// A file's name for one release, `{tag}` and `{version}` filled in.
pub(crate) fn filled(name: &str, tag: &str, version: &semver::Version) -> String {
    name.replace("{tag}", tag)
        .replace("{version}", &version.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// The product's name: the record knows the project by it, and it is the
    /// word its own output prints before a version (`furca 0.3.0`).
    pub name: String,
    /// The changelog the release adds a section to.
    pub changelog: String,
    /// Every file that carries the version, relative to the root. A Cargo
    /// workspace root covers its members and the versions of the path
    /// dependencies between them.
    pub manifests: Vec<String>,
    /// Texts whose versions are left as written: records of what happened,
    /// such as `docs/adr/`, and examples that show numbers of their own. A
    /// directory ends with `/`. The changelog is always one and need not be
    /// listed.
    #[serde(default)]
    pub as_written: Vec<String>,
    /// The other remotes the release goes to, by name: the branch and the
    /// tag, once the tag is out. A clone without one has nothing to push
    /// there, and that is not a problem with the release.
    #[serde(default)]
    pub mirrors: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bump {
    /// Shell commands run from the root once the new number is written and
    /// before the gate, in order: what has to be made by the new version
    /// itself, such as a fixture its own binary writes. The files they change
    /// go into the release commit with the bump; a file they make that git
    /// does not track stops the run, unless `new` names it.
    #[serde(default)]
    pub after: Vec<String>,
    /// The files those commands make for the first time in each release, with
    /// `{tag}` and `{version}` filled in: they are added to the release commit,
    /// and a run whose commands did not make one stops.
    #[serde(default)]
    pub new: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    /// Shell commands run from the root, in order; the first that fails stops
    /// the release before anything is committed.
    pub commands: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ci {
    pub provider: Provider,
    /// The workflow that has to be green on the release commit before it is
    /// tagged, as a file name in the provider's workflow directory.
    pub workflow: String,
    /// The workflow a tag starts to publish the packages, if there is one.
    pub publish: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Github,
    Forgejo,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Provider::Github => "GitHub",
            Provider::Forgejo => "Forgejo",
        }
    }

    /// Where the provider looks for workflow files.
    pub fn workflow_dir(self) -> &'static str {
        match self {
            Provider::Github => ".github/workflows",
            Provider::Forgejo => ".forgejo/workflows",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub registry: Registry,
    /// The name the registry knows the package by.
    pub name: String,
    /// The manifest that describes the package, relative to the root.
    pub manifest: String,
    /// The package this one ships the binary of, such as an npm wrapper
    /// around a crate's CLI: a package of another registry, which may have
    /// the same name. The two describe the product in the same words.
    pub wraps: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Registry {
    Crates,
    Npm,
}

impl Registry {
    pub fn label(self) -> &'static str {
        match self {
            Registry::Crates => "crates.io",
            Registry::Npm => "npm",
        }
    }
}

/// The steps after the publish, each at most once and always in this
/// order: the install, then the deploy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Post {
    pub install: Option<Install>,
    pub deploy: Option<Deploy>,
}

/// Install the released build for the owner with the repository's own
/// installers, `tools/install.ps1` and `tools/install.sh`, and prove it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Install {
    /// The program the installers put on the PATH; the project's name when
    /// left out. Its upper-cased name prefixes the installers' environment:
    /// `FURCA_VERSION`.
    pub bin: Option<String>,
    /// The other names the installers make for it, such as `tn` for
    /// `turnout`: each has to be the same build.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// The file of the release page that holds the program for a target, by
    /// target, where the name of the file does not say: a desktop release's
    /// `app_{version}_amd64.AppImage`. A file that is not an archive is the
    /// program itself. It is written as `[page] assets` writes it, and has to
    /// be one of them.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

/// Deploy with turnout from the repository: which stand it goes to is
/// turnout's own configuration, not this file's, and turnout checks the
/// stand's health.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Deploy {}

impl Config {
    /// Reads and checks `release.toml` at `root`.
    ///
    /// Every problem found is reported at once, so one edit can fix them all.
    pub fn load(root: &Path) -> Result<Self, Error> {
        let path = root.join(FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::NoConfig(root.to_path_buf()));
            }
            Err(source) => return Err(Error::Read { path, source }),
        };
        let config: Config =
            toml::from_str(&text).map_err(|e| Error::Config(vec![e.message().to_owned()]))?;
        let problems = config.problems(root);
        if problems.is_empty() {
            Ok(config)
        } else {
            Err(Error::Config(problems))
        }
    }

    fn problems(&self, root: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        let mut missing = |what: &str, path: &str| {
            if !root.join(path).is_file() {
                problems.push(format!("{what} `{path}` does not exist"));
            }
        };

        missing("the changelog", &self.project.changelog);
        for manifest in &self.project.manifests {
            missing("the manifest", manifest);
        }
        for package in &self.package {
            missing("the manifest of package", &package.manifest);
        }
        let dir = self.ci.provider.workflow_dir();
        missing("the CI workflow", &format!("{dir}/{}", self.ci.workflow));
        if let Some(publish) = &self.ci.publish {
            missing("the publish workflow", &format!("{dir}/{publish}"));
        }

        if self.project.name.trim().is_empty() {
            problems.push("`project.name` is empty".to_owned());
        }
        if self.project.manifests.is_empty() {
            problems.push(
                "`project.manifests` names no file, so nothing carries the version".to_owned(),
            );
        }
        for manifest in &self.project.manifests {
            if crate::manifest::Kind::of(manifest).is_none() {
                problems.push(format!(
                    "furca does not know where `{manifest}` keeps its version; a manifest is a Cargo.toml or a .json file"
                ));
            }
        }
        if self.gate.commands.iter().all(|c| c.trim().is_empty()) {
            problems.push(
                "`gate.commands` is empty, so nothing would stop a broken release".to_owned(),
            );
        }
        for entry in &self.project.as_written {
            if !root.join(entry).exists() {
                problems.push(format!("the `as_written` entry `{entry}` does not exist"));
            } else if root.join(entry).is_dir() != entry.ends_with('/') {
                problems.push(format!(
                    "the `as_written` entry `{entry}` must end with `/` exactly when it is a directory"
                ));
            }
        }

        for mirror in &self.project.mirrors {
            if mirror.is_empty() || mirror.contains(['/', ':', ' ']) || mirror.starts_with('-') {
                problems.push(format!(
                    "the `mirrors` entry `{mirror}` is not a remote's name; an address is the clone's own, kept by `git remote`"
                ));
            }
        }

        if !self.bump.new.is_empty() && self.bump.after.iter().all(|c| c.trim().is_empty()) {
            problems.push(
                "`bump.new` names files for the commands of `bump.after` to make, and there are none"
                    .to_owned(),
            );
        }
        for path in &self.bump.new {
            if path.split('/').any(|part| matches!(part, "" | "." | ".."))
                || path.contains(['\\', ':'])
            {
                problems.push(format!(
                    "the `bump.new` entry `{path}` is not a path from the root with `/` in it"
                ));
            } else if has_other_placeholder(path) {
                problems.push(format!(
                    "the `bump.new` entry `{path}` has a placeholder other than {{tag}} and {{version}}"
                ));
            }
        }
        if let Some(page) = &self.page {
            if page.assets.is_empty() {
                problems.push("`page.assets` names no file".to_owned());
            }
            for asset in &page.assets {
                if has_other_placeholder(asset) {
                    problems.push(format!(
                        "the asset `{asset}` has a placeholder other than {{tag}} and {{version}}"
                    ));
                }
            }
        }
        if let Some(updates) = &self.updates {
            problems.extend(updates.problems(root, self.page.as_ref()));
        }
        if let Some(install) = &self.post.install {
            for installer in self.installers() {
                if !root.join(installer).is_file() {
                    problems.push(format!("the installer `{installer}` does not exist"));
                }
            }
            let bin = self.bin(install);
            let named = |name: &str| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            };
            if !named(bin) {
                problems.push(format!(
                    "`post.install.bin` `{bin}` is not a program's name"
                ));
            }
            for alias in &install.aliases {
                if !named(alias) || alias == bin {
                    problems.push(format!(
                        "`post.install.aliases` has `{alias}`, which is not another program's name"
                    ));
                }
            }
            for (target, file) in &install.files {
                if crate::install::targets(target) != [target.as_str()] {
                    problems.push(format!(
                        "`post.install.files` has `{target}`, which is not a target such as `x86_64-unknown-linux-gnu`"
                    ));
                }
                if !self
                    .page
                    .as_ref()
                    .is_some_and(|page| page.assets.contains(file))
                {
                    problems.push(format!(
                        "`post.install.files` names `{file}` for {target}, which is not one of `page.assets`"
                    ));
                }
            }
        }

        let mut seen = BTreeSet::new();
        for package in &self.package {
            if !seen.insert((package.registry, package.name.as_str())) {
                problems.push(format!(
                    "{} `{}` is listed twice",
                    package.registry.label(),
                    package.name
                ));
            }
            if let Some(wrapped) = &package.wraps
                && self.wrapped(package).is_none()
            {
                problems.push(format!(
                    "{} `{}` wraps `{wrapped}`, which is not a package of another registry here",
                    package.registry.label(),
                    package.name
                ));
            }
        }
        problems
    }

    /// The installers the release needs: the ones for the systems the release
    /// page has files for. A page whose files do not say, or no `[page]` at
    /// all, needs both.
    pub fn installers(&self) -> Vec<&'static str> {
        let [windows, unix] = crate::install::INSTALLERS;
        let assets = self.page.iter().flat_map(|page| &page.assets);
        let targets = self.post.install.iter().flat_map(|i| i.files.keys());
        let systems: Vec<System> = assets
            .chain(targets)
            .filter_map(|name| system_of(name))
            .collect();
        [(System::Windows, windows), (System::Unix, unix)]
            .into_iter()
            .filter(|(system, _)| systems.is_empty() || systems.contains(system))
            .map(|(_, installer)| installer)
            .collect()
    }

    /// The program `[post.install]` installs: its `bin`, or the project's
    /// name.
    pub fn bin<'a>(&'a self, install: &'a Install) -> &'a str {
        install.bin.as_deref().unwrap_or(&self.project.name)
    }

    /// The package `package` wraps: the one of that name in another
    /// registry, so that a crate and its npm wrapper may share a name.
    pub fn wrapped(&self, package: &Package) -> Option<&Package> {
        let name = package.wraps.as_ref()?;
        self.package
            .iter()
            .find(|p| &p.name == name && p.registry != package.registry)
    }

    /// Whether the versions in the text at `path` are left as written: the
    /// changelog, or a file under an entry of `project.as_written`.
    pub fn is_as_written(&self, path: &str) -> bool {
        path == self.project.changelog
            || self.project.as_written.iter().any(|entry| {
                if entry.ends_with('/') {
                    path.starts_with(entry.as_str())
                } else {
                    path == entry
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{PageAssets, System, system_of};

    #[test]
    fn an_early_build_is_not_held_to_what_only_a_stable_release_has() {
        let page = PageAssets {
            assets: [
                "app-{tag}-x86_64-pc-windows-msvc.zip",
                "app-{tag}-aarch64-apple-darwin.tar.gz",
                "app_{version}_aarch64.dmg",
                "app_{version}_aarch64.app.tar.gz",
                "channels.json",
                "SHA256SUMS",
            ]
            .map(str::to_owned)
            .to_vec(),
        };
        let names = |version: &str| {
            page.names(
                &format!("v{version}"),
                &semver::Version::parse(version).expect("a version"),
            )
        };
        assert_eq!(names("2.0.0").len(), 6);
        assert_eq!(
            names("2.0.0-alpha.1"),
            [
                "app-v2.0.0-alpha.1-x86_64-pc-windows-msvc.zip",
                "SHA256SUMS"
            ]
        );
    }

    #[test]
    fn a_files_name_says_the_system_it_is_for_or_nothing() {
        for (asset, system) in [
            (
                "app-{tag}-x86_64-pc-windows-msvc.zip",
                Some(System::Windows),
            ),
            ("app_{version}_x64-setup.exe", Some(System::Windows)),
            ("app-{tag}-aarch64-apple-darwin.tar.gz", Some(System::Unix)),
            (
                "app-{tag}-x86_64-unknown-linux-gnu.tar.gz",
                Some(System::Unix),
            ),
            ("app_{version}_amd64.AppImage", Some(System::Unix)),
            ("app_{version}_aarch64.dmg", Some(System::Unix)),
            ("update.txt", None),
            ("app-{tag}.zip", None),
        ] {
            assert_eq!(system_of(asset), system, "{asset}");
        }
    }

    #[test]
    fn what_a_product_is_updated_with_is_on_the_page() {
        let root = tempfile::tempdir().expect("a directory");
        let updates = |bundles: &[(&str, &str)]| super::Updates {
            config: "tauri.conf.json".to_owned(),
            bundles: bundles
                .iter()
                .map(|(system, file)| ((*system).to_owned(), (*file).to_owned()))
                .collect(),
        };
        let page = |assets: &[&str]| PageAssets {
            assets: assets.iter().map(|a| (*a).to_owned()).collect(),
        };
        let said =
            updates(&[("win64", "app.exe")]).problems(root.path(), Some(&page(&["app.zip"])));
        assert_eq!(said.len(), 4, "{said:#?}");
        assert!(said[0].contains("`tauri.conf.json` does not exist"));
        assert!(said[1].contains("`win64`, which is not a system"));
        assert!(said[2].contains("names `app.exe` for win64"));
        assert!(said[3].contains("does not list `latest.json`"));

        std::fs::write(root.path().join("tauri.conf.json"), "{}").expect("it writes");
        let good = updates(&[("windows-x86_64", "app.exe")]);
        let listed = page(&["app.exe", "latest.json"]);
        assert!(good.problems(root.path(), Some(&listed)).is_empty());
        assert_eq!(updates(&[]).problems(root.path(), Some(&listed)).len(), 1);
        assert_eq!(good.problems(root.path(), None).len(), 2);
    }
}
