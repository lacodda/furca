//! What a lockfile says of a commit: how many packages it moved.
//!
//! The words of a commit are a poor witness of a dependency update. The one
//! that clears three audits reads `fix(deps)`, the one that takes the rest of
//! the latest reads `build`, and both moved the whole stack. The lockfile
//! cannot be misread: it holds every package at its version, before and after.

use std::collections::{BTreeMap, BTreeSet};

/// The lockfiles that can be read, by their file names.
const READ: [&str; 3] = ["Cargo.lock", "pnpm-lock.yaml", "package-lock.json"];

/// How many packages a commit moves before it is an update of the stack
/// rather than of one crate and what hangs on it. Over the line's own
/// history a pinned or patched crate moved five at the most.
pub const AN_UPDATE: usize = 10;

/// Each package from elsewhere, with every version of it that is locked.
type Locked = BTreeMap<String, BTreeSet<String>>;

/// Whether the file at `path` is a lockfile this can read.
pub fn readable(path: &str) -> bool {
    READ.contains(&name(path))
}

/// How many packages stand at a version in `after` that `before` did not
/// have. A package that came or went is not one that moved: that is a feature
/// taking a dependency, not the stack growing older or younger.
pub fn moved(path: &str, before: &[u8], after: &[u8]) -> usize {
    let (before, after) = (locked(path, before), locked(path, after));
    after
        .iter()
        .filter(|(package, versions)| {
            before
                .get(*package)
                .is_some_and(|old| !versions.is_subset(old))
        })
        .count()
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The packages the lockfile holds. One that does not parse holds none: a
/// check about age is no place to find fault with it.
fn locked(path: &str, bytes: &[u8]) -> Locked {
    let text = String::from_utf8_lossy(bytes);
    let packages = match name(path) {
        "Cargo.lock" => cargo(&text),
        "pnpm-lock.yaml" => pnpm(&text),
        "package-lock.json" => npm(&text),
        _ => None,
    };
    let mut locked = Locked::new();
    for (package, version) in packages.unwrap_or_default() {
        locked.entry(package).or_default().insert(version);
    }
    locked
}

/// Every `[[package]]` with a source: the repository's own have none, and
/// move with each release.
fn cargo(text: &str) -> Option<Vec<(String, String)>> {
    let lock: toml::Table = toml::from_str(text).ok()?;
    let packages = lock.get("package")?.as_array()?;
    Some(
        packages
            .iter()
            .filter(|package| package.get("source").is_some())
            .filter_map(|package| {
                let field = |key: &str| Some(package.get(key)?.as_str()?.to_owned());
                Some((field("name")?, field("version")?))
            })
            .collect(),
    )
}

/// The keys of the top-level `packages:` - `name@version:`, two spaces in. The
/// file runs to a megabyte, and its shape is a program's: reading its lines
/// costs a hundredth of reading it as YAML.
fn pnpm(text: &str) -> Option<Vec<(String, String)>> {
    let packages = text
        .lines()
        .skip_while(|line| *line != "packages:")
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with(' '));
    Some(
        packages
            .filter_map(|line| line.strip_prefix("  ")?.strip_suffix(':'))
            .filter(|key| !key.starts_with(' '))
            .filter_map(|key| {
                let key = key.trim_matches('\'').trim_start_matches('/');
                // Peers stand in brackets behind the version, and have an
                // `@` of their own.
                let key = key.split('(').next()?;
                let (package, version) = key.rsplit_once('@')?;
                (!package.is_empty()).then(|| (package.to_owned(), version.to_owned()))
            })
            .collect(),
    )
}

/// The entries of `packages`, by the place each is installed at.
fn npm(text: &str) -> Option<Vec<(String, String)>> {
    let lock: serde_json::Value = serde_json::from_str(text).ok()?;
    Some(
        lock.get("packages")?
            .as_object()?
            .iter()
            .filter_map(|(place, package)| {
                let (_, name) = place.rsplit_once("node_modules/")?;
                Some((
                    name.to_owned(),
                    package.get("version")?.as_str()?.to_owned(),
                ))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cargo_lock(own: &str, packages: &[(&str, &str)]) -> String {
        let mut lock =
            format!("version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"{own}\"\n");
        for (name, version) in packages {
            lock.push_str(&format!(
                "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
            ));
        }
        lock
    }

    #[test]
    fn a_package_moves_when_it_stands_at_a_version_it_did_not() {
        let before = cargo_lock(
            "0.1.0",
            &[("anyhow", "1.0.1"), ("syn", "2.0.1"), ("tar", "0.4.1")],
        );
        let after = cargo_lock(
            "0.2.0",
            &[
                ("anyhow", "1.0.2"),
                ("syn", "2.0.1"),
                ("syn", "3.0.0"),
                ("zip", "9.0.0"),
            ],
        );
        // anyhow and syn; not zip that came, tar that went, or the project
        // itself, whose own release this is.
        assert_eq!(moved("Cargo.lock", before.as_bytes(), after.as_bytes()), 2);
        assert_eq!(
            moved("web/Cargo.lock", after.as_bytes(), after.as_bytes()),
            0
        );
        // One of two versions dropped is nobody moving.
        let dropped = cargo_lock("0.2.0", &[("anyhow", "1.0.2"), ("syn", "3.0.0")]);
        assert_eq!(moved("Cargo.lock", after.as_bytes(), dropped.as_bytes()), 0);
    }

    #[test]
    fn pnpm_and_npm_lockfiles_are_read() {
        let pnpm = |astro: &str, react: &str| {
            format!(
                "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    dependencies:\n      astro:\n        version: 1.0.0\n\npackages:\n\n  '@astrojs/react@{react}':\n    resolution: {{integrity: sha512-a}}\n    engines: {{node: '>=22'}}\n\n  astro@{astro}:\n    resolution: {{integrity: sha512-b}}\n    peerDependencies:\n      vite: ^8\n\nsnapshots:\n\n  astro@7.0.0(vite@8.0.0):\n    dependencies: {{}}\n"
            )
        };
        let before = pnpm("6.0.0", "4.0.0");
        for (after, expected) in [
            (pnpm("6.0.0", "4.0.0"), 0),
            (pnpm("6.1.0", "4.0.0"), 1),
            (pnpm("6.1.0", "4.0.1"), 2),
        ] {
            assert_eq!(
                moved("docs/pnpm-lock.yaml", before.as_bytes(), after.as_bytes()),
                expected
            );
        }

        let npm = |version: &str| {
            format!(
                r#"{{"packages": {{"": {{"version": "{version}"}}, "node_modules/a": {{"version": "{version}"}}, "node_modules/b/node_modules/@s/c": {{"version": "1.0.0"}}}}}}"#
            )
        };
        let (before, after) = (npm("1.0.0"), npm("2.0.0"));
        assert_eq!(
            moved("package-lock.json", before.as_bytes(), after.as_bytes()),
            1,
            "the project's own number is not a package"
        );
    }

    #[test]
    fn a_file_that_does_not_parse_moved_nothing() {
        let lock = cargo_lock("0.1.0", &[("anyhow", "1.0.1")]);
        assert_eq!(moved("Cargo.lock", b"<<<<<<< ours", lock.as_bytes()), 0);
        assert_eq!(moved("package-lock.json", b"{", b"{}"), 0);
        assert!(readable("web/pnpm-lock.yaml") && !readable("yarn.lock"));
    }
}
