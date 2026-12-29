//! Where a repository writes its version, and what its packages say about
//! themselves.
//!
//! What is read here is exactly what the bump touches, so the plan can show
//! it before a run makes it; the bump itself is `bump.rs`.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::config::{Package, Registry};
use crate::error::Error;

/// The kinds of manifest the engine can read a version from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A `Cargo.toml`: a package, a workspace root, or both.
    Cargo,
    /// A JSON file with a top-level `"version"`: `package.json`,
    /// `tauri.conf.json`.
    Json,
}

impl Kind {
    pub fn of(path: &str) -> Option<Kind> {
        let name = path.rsplit('/').next().unwrap_or(path);
        if name == "Cargo.toml" {
            Some(Kind::Cargo)
        } else if name.ends_with(".json") {
            Some(Kind::Json)
        } else {
            None
        }
    }
}

/// One place a version is written: a file and the key inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Field {
    /// The file, relative to the root, with `/` separators.
    pub path: String,
    /// The key, dotted: `workspace.package.version`,
    /// `dependencies.furca-core.version`, `version`, `dependencies.furca`, or
    /// for a lockfile `package.furca-core.version`.
    pub key: String,
    /// The value as written.
    pub version: String,
    /// Where exactly the value sits, for the bump: the dotted key is for
    /// reading, and is ambiguous once a key holds a dot itself.
    #[serde(skip)]
    pub(crate) place: Place,
}

/// Where a version sits inside its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    /// A key path in a TOML document.
    Toml(Vec<String>),
    /// The `[[package]]` entry of a workspace member in a `Cargo.lock`.
    Lock(String),
    /// A key path in a JSON document.
    Json(Vec<String>),
}

/// What a set of manifests says, and what could not be read from it.
#[derive(Debug, Default)]
pub struct Versions {
    pub fields: Vec<Field>,
    /// The workspace members that keep a version of their own, each as its
    /// manifest says it: the release neither compares nor moves them.
    pub own: Vec<Field>,
    pub problems: Vec<String>,
}

/// Reads every version field the manifests hold. A Cargo workspace root
/// brings in its members, the path dependencies between them, and the
/// entries its tracked `Cargo.lock` keeps for those members: a lockfile
/// that still names the old number is rewritten by the first build, and the
/// release commit would leave that change behind.
///
/// A workspace that keeps one version for its members in
/// `[workspace.package]` may have a member that does not take it: a crate
/// with a life of its own, whose number moves when it changes and not when
/// the product is released. Such a member writes a `version` itself, and the
/// release leaves it alone, with every dependency on it and its entry in the
/// lockfile. One the release publishes - `published` says which, by manifest -
/// or whose manifest is listed by name is the product's after all.
///
/// Where the root is a package itself its members write their versions out,
/// and one that differs is a mistake - unless the member is `publish = false`:
/// a crate nobody outside takes cannot go out under a wrong number, and it too
/// may count for itself.
///
/// Among the JSON manifests a dependency on another one of them, written as
/// an exact version, is the same number: a package that wraps the one beside
/// it asks for the wrapper of its own release. A range, an alias or
/// `workspace:*` says something else and stays.
pub fn versions(
    root: &Path,
    manifests: &[String],
    published: &dyn Fn(&str) -> bool,
    tracked: &dyn Fn(&str) -> bool,
) -> Result<Versions, Error> {
    let mut out = Versions::default();
    let carried = |path: &str| published(path) || manifests.iter().any(|m| m == path);
    let mut packages = Vec::new();
    for manifest in manifests {
        match Kind::of(manifest) {
            Some(Kind::Cargo) => cargo_versions(root, manifest, &carried, tracked, &mut out)?,
            Some(Kind::Json) => {
                let value = read_json(root, manifest)?;
                match value.get("version").and_then(|v| v.as_str()) {
                    Some(version) => out.fields.push(Field {
                        path: manifest.clone(),
                        key: "version".to_owned(),
                        version: version.to_owned(),
                        place: Place::Json(vec!["version".to_owned()]),
                    }),
                    None => out
                        .problems
                        .push(format!("`{manifest}` has no top-level \"version\"")),
                }
                packages.push((manifest, value));
            }
            // Config::load has already refused these.
            None => {}
        }
    }
    json_pins(&packages, &mut out);
    Ok(out)
}

/// The dependencies of the JSON manifests on one another that pin an exact
/// version.
fn json_pins(packages: &[(&String, serde_json::Value)], out: &mut Versions) {
    const KINDS: [&str; 4] = [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ];
    let names: Vec<&str> = packages
        .iter()
        .filter_map(|(_, package)| package.get("name")?.as_str())
        .collect();
    for (manifest, package) in packages {
        for kind in KINDS {
            let pins = package.get(kind).and_then(|d| d.as_object());
            for (name, version) in pins.into_iter().flatten() {
                let Some(version) = version.as_str() else {
                    continue;
                };
                if names.contains(&name.as_str()) && semver::Version::parse(version).is_ok() {
                    out.fields.push(Field {
                        path: (*manifest).clone(),
                        key: format!("{kind}.{name}"),
                        version: version.to_owned(),
                        place: Place::Json(vec![kind.to_owned(), name.clone()]),
                    });
                }
            }
        }
    }
}

fn cargo_versions(
    root: &Path,
    manifest: &str,
    carried: &dyn Fn(&str) -> bool,
    tracked: &dyn Fn(&str) -> bool,
    out: &mut Versions,
) -> Result<(), Error> {
    let table = read_toml(root, manifest)?;
    let shared = string_at(&table, &["workspace", "package", "version"]).map(str::to_owned);
    if let Some(version) = &shared {
        out.fields.push(field(
            manifest,
            &["workspace", "package", "version"],
            version,
        ));
    }

    let base = parent(manifest);
    let members = members(root, &base, &table, &mut out.problems)?;
    let mut tables = vec![(manifest.to_owned(), table)];
    for member in &members {
        let path = join(&base, member, "Cargo.toml");
        if path == manifest {
            continue;
        }
        let member_table = read_toml(root, &path)?;
        tables.push((path, member_table));
    }

    // The packages whose version the bump moves, by name: the lockfile keeps
    // an entry for each.
    let mut bumped = Vec::new();
    // The directories of the members that keep a version of their own.
    let mut own_dirs = Vec::new();
    let root_version = string_at(&tables[0].1, &["package", "version"]).map(str::to_owned);
    for (path, table) in &tables {
        let name = string_at(table, &["package", "name"]).map(str::to_owned);
        if let Some(version) = string_at(table, &["package", "version"]) {
            let written = field(path, &["package", "version"], version);
            let apart = shared.is_some()
                || (root_version.as_deref().is_some_and(|root| root != version)
                    && !is_published(table));
            if apart && !carried(path) {
                own_dirs.push(parent(path));
                out.own.push(written);
                continue;
            }
            out.fields.push(written);
            bumped.extend(name);
        } else if shared.is_some() && inherits(table, "version") {
            bumped.extend(name);
        }
    }

    // A path dependency on a member names the member's version as well; a
    // path dependency outside the workspace, or on a member with a version of
    // its own, is another number.
    let member_dirs: Vec<String> = members.iter().map(|m| join(&base, m, "")).collect();
    for (path, table) in &tables {
        let dir = parent(path);
        for (keys, dependency) in dependencies(table) {
            let Some(dep_path) = dependency.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(version) = dependency.get("version").and_then(|v| v.as_str()) else {
                continue;
            };
            let target = join(&dir, dep_path, "");
            if member_dirs.contains(&target) && !own_dirs.contains(&target) {
                out.fields.push(field(path, &keys, version));
            }
        }
    }

    let lock = join(&base, "Cargo.lock", "");
    if !bumped.is_empty() && tracked(&lock) && root.join(&lock).is_file() {
        let text = read_toml(root, &lock)?;
        for entry in text
            .get("package")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_table())
        {
            let (Some(name), Some(version)) = (
                entry.get("name").and_then(|v| v.as_str()),
                entry.get("version").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            // A member is built from its path: its entry has no source.
            if entry.get("source").is_none() && bumped.iter().any(|b| b == name) {
                out.fields.push(Field {
                    path: lock.clone(),
                    key: format!("package.{name}.version"),
                    version: version.to_owned(),
                    place: Place::Lock(name.to_owned()),
                });
            }
        }
    }
    Ok(())
}

/// Whether a package may go to a registry at all: it does unless it says
/// `publish = false`.
fn is_published(table: &toml::Table) -> bool {
    table
        .get("package")
        .and_then(|package| package.get("publish"))
        .and_then(|publish| publish.as_bool())
        != Some(false)
}

/// Whether `package.<key>` is `{ workspace = true }`.
fn inherits(table: &toml::Table, key: &str) -> bool {
    table
        .get("package")
        .and_then(|p| p.get(key))
        .and_then(|v| v.get("workspace"))
        .and_then(|w| w.as_bool())
        == Some(true)
}

/// The workspace members of a root manifest, relative to its directory.
fn members(
    root: &Path,
    base: &str,
    table: &toml::Table,
    problems: &mut Vec<String>,
) -> Result<Vec<String>, Error> {
    let Some(workspace) = table.get("workspace").and_then(|w| w.as_table()) else {
        return Ok(Vec::new());
    };
    let list = |key: &str| -> Vec<String> {
        workspace
            .get(key)
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let exclude = list("exclude");
    let mut members = Vec::new();
    for entry in list("members") {
        if let Some(prefix) = entry.strip_suffix("/*") {
            let dir = root.join(join(base, prefix, ""));
            let read = std::fs::read_dir(&dir).map_err(|source| Error::Read {
                path: dir.clone(),
                source,
            })?;
            let mut found: Vec<String> = read
                .flatten()
                .filter(|e| e.path().join("Cargo.toml").is_file())
                .filter_map(|e| e.file_name().to_str().map(|n| format!("{prefix}/{n}")))
                .collect();
            found.sort();
            members.extend(found);
        } else if entry.contains(['*', '?', '[']) {
            problems.push(format!(
                "the workspace member pattern `{entry}` is not read: furca reads `*` only as a whole last component"
            ));
        } else {
            members.push(entry);
        }
    }
    members.retain(|m| !exclude.contains(m));
    Ok(members)
}

/// Every dependency table of a manifest, with the key path of its
/// `version`: `dependencies.<name>.version`, and the same under
/// `dev-dependencies`, `build-dependencies`, `workspace.dependencies` and
/// each `target.<cfg>`.
fn dependencies(table: &toml::Table) -> Vec<(Vec<String>, &toml::Table)> {
    const KINDS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];
    fn collect<'t>(
        out: &mut Vec<(Vec<String>, &'t toml::Table)>,
        prefix: &[&str],
        deps: Option<&'t toml::Value>,
    ) {
        let Some(deps) = deps.and_then(|d| d.as_table()) else {
            return;
        };
        for (name, value) in deps {
            if let Some(dependency) = value.as_table() {
                let mut keys: Vec<String> = prefix.iter().map(|k| (*k).to_owned()).collect();
                keys.push(name.clone());
                keys.push("version".to_owned());
                out.push((keys, dependency));
            }
        }
    }
    let mut out = Vec::new();
    for kind in KINDS {
        collect(&mut out, &[kind], table.get(kind));
    }
    if let Some(workspace) = table.get("workspace").and_then(|w| w.as_table()) {
        collect(
            &mut out,
            &["workspace", "dependencies"],
            workspace.get("dependencies"),
        );
    }
    if let Some(targets) = table.get("target").and_then(|t| t.as_table()) {
        for (cfg, target) in targets {
            for kind in KINDS {
                collect(&mut out, &["target", cfg, kind], target.get(kind));
            }
        }
    }
    out
}

/// What a package's manifest says about it, as its registry will show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub name: Option<String>,
    pub description: Option<String>,
    /// The README the registry page renders, relative to the root; `None`
    /// when the manifest names none.
    pub readme: Option<String>,
    /// Whether the manifest allows publishing at all.
    pub publishable: bool,
    /// The version is `version.workspace = true`: the workspace root
    /// carries it.
    pub inherits_version: bool,
}

/// Reads the metadata of `package` from its manifest, following
/// `*.workspace = true` to the workspace root at `root/Cargo.toml`.
pub fn meta(root: &Path, package: &Package) -> Result<Meta, Error> {
    match package.registry {
        Registry::Crates => {
            let table = read_toml(root, &package.manifest)?;
            let workspace = if root.join("Cargo.toml").is_file() {
                read_toml(root, "Cargo.toml")?
            } else {
                toml::Table::new()
            };
            let inherited = |key: &str| -> Option<&toml::Value> {
                let own = table.get("package")?.get(key)?;
                if own.get("workspace").and_then(|w| w.as_bool()) == Some(true) {
                    workspace.get("workspace")?.get("package")?.get(key)
                } else {
                    Some(own)
                }
            };
            let dir = parent(&package.manifest);
            let readme = match table.get("package").and_then(|p| p.get("readme")) {
                Some(own) if own.get("workspace").and_then(|w| w.as_bool()) == Some(true) => {
                    inherited("readme")
                        .and_then(|v| v.as_str())
                        .map(|p| join("", p, ""))
                }
                Some(own) => own.as_str().map(|p| join(&dir, p, "")),
                None => None,
            };
            let publishable = match table.get("package").and_then(|p| p.get("publish")) {
                Some(toml::Value::Boolean(allowed)) => *allowed,
                Some(toml::Value::Array(registries)) => !registries.is_empty(),
                _ => true,
            };
            Ok(Meta {
                name: string_at(&table, &["package", "name"]).map(str::to_owned),
                description: inherited("description")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
                readme,
                publishable,
                inherits_version: inherits(&table, "version"),
            })
        }
        Registry::Npm => {
            let value = read_json(root, &package.manifest)?;
            let text = |key: &str| value.get(key).and_then(|v| v.as_str()).map(str::to_owned);
            Ok(Meta {
                name: text("name"),
                description: text("description"),
                readme: None,
                publishable: value.get("private").and_then(|v| v.as_bool()) != Some(true),
                inherits_version: false,
            })
        }
    }
}

/// The web links a manifest shows on its registry page - homepage,
/// documentation, repository - in that order, following `*.workspace =
/// true` to the workspace root at `root/Cargo.toml`. A workspace root
/// without a package of its own shows its `[workspace.package]` ones.
pub(crate) fn links(root: &Path, path: &str) -> Result<Vec<String>, Error> {
    const KEYS: [&str; 3] = ["homepage", "documentation", "repository"];
    let mut links = Vec::new();
    match Kind::of(path) {
        Some(Kind::Cargo) => {
            let table = read_toml(root, path)?;
            let workspace = if path != "Cargo.toml" && root.join("Cargo.toml").is_file() {
                read_toml(root, "Cargo.toml")?
            } else {
                table.clone()
            };
            let shared = |key: &str| {
                workspace
                    .get("workspace")?
                    .get("package")?
                    .get(key)?
                    .as_str()
                    .map(str::to_owned)
            };
            for key in KEYS {
                let link = match table.get("package").and_then(|p| p.get(key)) {
                    Some(own) if own.get("workspace").and_then(|w| w.as_bool()) == Some(true) => {
                        shared(key)
                    }
                    Some(own) => own.as_str().map(str::to_owned),
                    None if table.get("package").is_none() => shared(key),
                    None => None,
                };
                links.extend(link);
            }
        }
        Some(Kind::Json) => {
            let value = read_json(root, path)?;
            for key in KEYS {
                let link = match value.get(key) {
                    Some(serde_json::Value::String(url)) => Some(url.clone()),
                    // npm's `"repository": { "type": "git", "url": "git+https://..." }`.
                    Some(object) => object.get("url").and_then(|u| u.as_str()).map(|u| {
                        u.trim_start_matches("git+")
                            .trim_end_matches(".git")
                            .to_owned()
                    }),
                    None => None,
                };
                links.extend(link);
            }
        }
        None => {}
    }
    links.retain(|l| l.starts_with("https://") || l.starts_with("http://"));
    Ok(links)
}

fn field<K: AsRef<str>>(path: &str, keys: &[K], version: &str) -> Field {
    let keys: Vec<String> = keys.iter().map(|k| k.as_ref().to_owned()).collect();
    Field {
        path: path.to_owned(),
        key: keys.join("."),
        version: version.to_owned(),
        place: Place::Toml(keys),
    }
}

fn read_toml(root: &Path, path: &str) -> Result<toml::Table, Error> {
    let full = root.join(path);
    let text = std::fs::read_to_string(&full).map_err(|source| Error::Read {
        path: full.clone(),
        source,
    })?;
    text.parse::<toml::Table>()
        .map_err(|e| Error::Config(vec![format!("`{path}` is not valid TOML: {}", e.message())]))
}

fn read_json(root: &Path, path: &str) -> Result<serde_json::Value, Error> {
    let full = root.join(path);
    let text = std::fs::read_to_string(&full).map_err(|source| Error::Read {
        path: full.clone(),
        source,
    })?;
    serde_json::from_str(&text)
        .map_err(|e| Error::Config(vec![format!("`{path}` is not valid JSON: {e}")]))
}

fn string_at<'t>(table: &'t toml::Table, keys: &[&str]) -> Option<&'t str> {
    let (first, rest) = keys.split_first()?;
    let mut value = table.get(*first)?;
    for key in rest {
        value = value.get(*key)?;
    }
    value.as_str()
}

/// The directory of a root-relative path, `""` for the root itself.
fn parent(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(dir, _)| dir.to_owned())
        .unwrap_or_default()
}

/// `base/relative/file`, normalised lexically to a root-relative path with
/// `/` separators: `crates/furca-cli` + `../furca-core` is
/// `crates/furca-core`. Paths are compared as components, never as text.
pub(crate) fn join(base: &str, relative: &str, file: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let joined: PathBuf = Path::new(base).join(relative).join(file);
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            _ => {}
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::{Kind, join};

    #[test]
    fn a_relative_path_is_resolved_against_its_base() {
        assert_eq!(
            join("crates/furca-cli", "../furca-core", ""),
            "crates/furca-core"
        );
        assert_eq!(join("crates/furca-cli", "../../README.md", ""), "README.md");
        assert_eq!(join("", "crates/*", "Cargo.toml"), "crates/*/Cargo.toml");
        assert_eq!(
            join("a", r"b\c", ""),
            if cfg!(windows) { "a/b/c" } else { r"a/b\c" }
        );
    }

    #[test]
    fn the_kind_of_a_manifest_is_its_file_name() {
        assert_eq!(Kind::of("Cargo.toml"), Some(Kind::Cargo));
        assert_eq!(Kind::of("crates/x/Cargo.toml"), Some(Kind::Cargo));
        assert_eq!(Kind::of("npm/package.json"), Some(Kind::Json));
        assert_eq!(Kind::of("pyproject.toml"), None);
    }

    #[test]
    fn the_links_a_manifest_shows_follow_the_workspace() {
        let dir = tempfile::tempdir().expect("temp dir");
        let write = |path: &str, text: &str| {
            let full = dir.path().join(path);
            std::fs::create_dir_all(full.parent().expect("a parent")).expect("dirs");
            std::fs::write(full, text).expect("write");
        };
        write(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nhomepage = \"https://demo.example/\"\nrepository = \"https://forge.example/demo\"\n",
        );
        write(
            "crates/demo/Cargo.toml",
            "[package]\nname = \"demo\"\nhomepage.workspace = true\ndocumentation = \"https://docs.example/demo\"\n",
        );
        write(
            "npm/package.json",
            r#"{ "homepage": "https://demo.example/", "repository": { "type": "git", "url": "git+https://forge.example/demo.git" }, "bugs": "x" }"#,
        );
        let links = |path: &str| super::links(dir.path(), path).expect("reads");
        assert_eq!(
            links("Cargo.toml"),
            ["https://demo.example/", "https://forge.example/demo"]
        );
        assert_eq!(
            links("crates/demo/Cargo.toml"),
            ["https://demo.example/", "https://docs.example/demo"],
            "a package shows its own and what it inherits, not every shared link"
        );
        assert_eq!(
            links("npm/package.json"),
            ["https://demo.example/", "https://forge.example/demo"]
        );
    }
}
