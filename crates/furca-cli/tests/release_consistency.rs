//! Guards the facts that must agree across every shop window before a release.
//!
//! Versions drift between manifests the moment one of them is bumped by hand,
//! and a second README appears the moment someone needs a shorter one. Both
//! failures are only visible after publishing, so they are checked here. The
//! rules the whole line shares are the release engine's and run through it;
//! the rest are furca's own: its mark, its docs site, its command pages, its
//! installers.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/furca-cli has a parent")
        .parent()
        .expect("crates/ has a parent")
        .to_path_buf()
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// The rules every repository of the line shares - one version across the
/// manifests and the path dependencies between crates, one README with
/// absolute links, packages that describe themselves, no stale version in a
/// text - live in furca-release, and are checked here on furca itself through
/// the same `release.toml` a release reads.
///
/// The checks that need the history or the registries (the number, the
/// commits, the age of the stack, the changelog's sections) are left to
/// `furca release plan`: CI checks out one commit and no tags.
#[test]
fn the_release_engine_finds_nothing_in_the_way() {
    use furca_release::{Release, Sources, Status};

    let release = Release::open(repo_root()).expect("release.toml reads and holds together");
    let plan = release
        .plan(&Sources {
            registries: None,
            record: None,
            now: std::time::SystemTime::now(),
        })
        .expect("a plan");
    let names = [
        "manifests",
        "readme",
        "descriptions",
        "texts",
        "trigger",
        "installers",
    ];
    for name in names {
        let check = plan
            .checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("the plan has no `{name}` check any more"));
        assert_ne!(
            check.status,
            Status::Fail,
            "{name}: {}
  {}",
            check.summary,
            check.details.join(
                "
  "
            )
        );
    }
}

/// The docs site and the window are packages of their own that nothing
/// publishes, so the engine does not look for a README there; a scaffold puts
/// one in both, and it would drift from the root one.
#[test]
fn neither_the_docs_nor_the_window_keep_a_readme() {
    for candidate in ["docs/README.md", "src-tauri/README.md"] {
        assert!(
            !repo_root().join(candidate).exists(),
            "{candidate} is a second README; the root one is the only source"
        );
    }
}

/// The copies of the mark that must be byte-identical to each other.
///
/// The repo does not check these against the vault master (CI cannot see the
/// author's machine); it checks that the copies committed under `assets/` and
/// `docs/` agree with each other, so a hand-edit or a partial re-export shows
/// up as a failure here instead of as a mismatched mark on one surface.
#[test]
fn the_brand_svgs_are_identical_copies() {
    let root = repo_root();
    let logo = std::fs::read(root.join("assets/logo.svg")).expect("assets/logo.svg is missing");

    let docs_logo = std::fs::read(root.join("docs/src/assets/logo.svg"))
        .expect("docs/src/assets/logo.svg is missing");
    assert_eq!(
        docs_logo, logo,
        "docs/src/assets/logo.svg has drifted from assets/logo.svg — both must be the L mark, byte for byte"
    );

    let s = std::fs::read(root.join("assets/logo-s.svg")).expect("assets/logo-s.svg is missing");
    let favicon = std::fs::read(root.join("docs/public/favicon.svg"))
        .expect("docs/public/favicon.svg is missing");
    assert_eq!(
        favicon, s,
        "docs/public/favicon.svg has drifted from assets/logo-s.svg — both must be the S mark, byte for byte"
    );

    // logo-m.svg and banner.svg have no second copy elsewhere in the repo
    // today; they still have to exist so a future copy has something to
    // match.
    for solo in ["assets/logo-m.svg", "assets/banner.svg"] {
        assert!(root.join(solo).exists(), "{solo} is missing");
    }
}

/// The icon the application ships with is the one in `assets/`.
///
/// Both are written by `lyrn assets`; if this fails, run it.
#[test]
fn the_application_icon_matches_the_brand_icon() {
    let root = repo_root();
    let ours = std::fs::read(root.join("src-tauri/icons/icon.ico"))
        .expect("the application icon is missing");
    let brand = std::fs::read(root.join("assets/icon.ico")).expect("the brand icon is missing");

    assert_eq!(
        ours, brand,
        "src-tauri/icons/icon.ico has fallen behind assets/icon.ico — re-run `lyrn assets`"
    );
}

/// The icon's largest image comes first.
///
/// Windows itself does not care — it picks the entry closest to the size it
/// asked for. `tauri-codegen` does: it takes `entries()[0]` verbatim as the
/// window icon, so whatever is first is what the titlebar is scaled from. A
/// 16x16 first entry means the titlebar is stretched from sixteen pixels and
/// looks smeared.
#[test]
fn the_largest_icon_image_comes_first() {
    let ico =
        std::fs::read(repo_root().join("assets/icon.ico")).expect("the brand icon is missing");

    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(count > 1, "an icon with one size cannot serve every place");

    // Byte 0 of each 16-byte directory entry is the width; 0 encodes 256.
    let widths: Vec<u32> = (0..count)
        .map(|index| match ico[6 + 16 * index] {
            0 => 256,
            width => u32::from(width),
        })
        .collect();

    let mut descending = widths.clone();
    descending.sort_unstable_by(|a, b| b.cmp(a));

    assert_eq!(
        widths, descending,
        "icon.ico must list its images largest first. Re-run `lyrn assets`"
    );
}

/// One entry of an `.ico` directory: just enough to find and decode its
/// payload. Mirrors the layout `lyrn assets` writes.
struct IcoEntry {
    size: u32,
    offset: usize,
    length: usize,
}

fn ico_entries(ico: &[u8]) -> Vec<IcoEntry> {
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    (0..count)
        .map(|index| {
            let at = 6 + 16 * index;
            let size = match ico[at] {
                0 => 256,
                width => u32::from(width),
            };
            let length =
                u32::from_le_bytes([ico[at + 8], ico[at + 9], ico[at + 10], ico[at + 11]]) as usize;
            let offset =
                u32::from_le_bytes([ico[at + 12], ico[at + 13], ico[at + 14], ico[at + 15]])
                    as usize;
            IcoEntry {
                size,
                offset,
                length,
            }
        })
        .collect()
}

/// Every size in `assets/icon.ico` carries the level of the mark that reads
/// at it.
///
/// L and M plate the mark in near-black (`#1B2126`) with a gradient outline
/// and code; S fills the whole hexagon with the gradient and sets dark text
/// on it, which is the only rendering that still reads as a colour block at
/// icon sizes. A sample a quarter of the way across the image, vertically
/// centred, lands inside the hexagon and away from the code glyphs, so its
/// brightness tells the two renderings apart: the filled S tile is bright
/// (measured ~230-300 on R+G+B at 16-24px), the near-black plate is dark
/// (~100 at every size M and up).
///
/// Proven by rejection when the icons were drawn by a script of furca's own:
/// pointing a plated size (32px+) at the S master and rebuilding
/// `assets/icon.ico` made this test fail. `lyrn assets` draws them by the
/// same canon now, and this holds its output to it.
#[test]
fn every_size_carries_the_level_that_reads_at_it() {
    let ico =
        std::fs::read(repo_root().join("assets/icon.ico")).expect("the brand icon is missing");

    for entry in ico_entries(&ico) {
        let payload = &ico[entry.offset..entry.offset + entry.length];
        let decoder = png::Decoder::new(std::io::Cursor::new(payload));
        let mut reader = decoder
            .read_info()
            .unwrap_or_else(|e| panic!("the {}px entry is not a PNG: {e}", entry.size));
        let mut buf = vec![
            0;
            reader
                .output_buffer_size()
                .expect("PNG header declares no size")
        ];
        let info = reader
            .next_frame(&mut buf)
            .unwrap_or_else(|e| panic!("cannot decode the {}px entry: {e}", entry.size));
        let bytes = &buf[..info.buffer_size()];
        let channels = info.color_type.samples();
        assert_eq!(
            info.width, entry.size,
            "the {}px entry holds a {}px image",
            entry.size, info.width
        );

        // A quarter of the way across, vertically centred: inside the
        // hexagon, clear of the code and the graph trace beneath it.
        let x = (info.width / 4) as usize;
        let y = (info.height / 2) as usize;
        let stride = info.width as usize * channels;
        let at = y * stride + x * channels;
        let sample = &bytes[at..at + channels];

        assert!(
            sample.len() >= 3,
            "the {}px image has fewer than 3 colour channels",
            entry.size
        );
        let brightness = u32::from(sample[0]) + u32::from(sample[1]) + u32::from(sample[2]);
        let filled = brightness > 180;

        if entry.size <= 24 {
            assert!(
                filled,
                "the {}px image is not the filled S tile (sample {sample:?}); at 24px and below only the filled tile reads as a colour block",
                entry.size
            );
        } else {
            assert!(
                !filled,
                "the {}px image is the filled S tile (sample {sample:?}), not the plated M/L mark — the level rule puts S at 24px and below",
                entry.size
            );
        }
    }
}

/// `site`, `base` and the crates' `homepage` name the same place.
///
/// A docs site lives either on github.io under `/furca` (needs `base`) or on
/// its own domain from the root (`docs/public/CNAME`, no `base`). A mix of the
/// two builds fine and serves bare HTML with every asset 404 — it lived on a
/// sibling project's production site for a month with no gate noticing.
#[test]
fn the_docs_site_agrees_with_itself_about_where_it_lives() {
    let astro = read("docs/astro.config.mjs");
    let site = astro
        .lines()
        .find_map(|line| line.trim().strip_prefix("site:"))
        .map(|value| value.trim().trim_matches(['\'', ',', '"']).to_owned())
        .expect("`site` not found in docs/astro.config.mjs");
    let has_base = astro
        .lines()
        .any(|line| !line.trim_start().starts_with("//") && line.trim().starts_with("base:"));
    let cname = std::fs::read_to_string(repo_root().join("docs/public/CNAME"))
        .ok()
        .map(|text| text.trim().to_owned());

    let expected_home = match &cname {
        Some(domain) => {
            assert_eq!(
                site,
                format!("https://{domain}"),
                "docs/public/CNAME says `{domain}` but astro.config.mjs builds for `{site}`"
            );
            assert!(
                !has_base,
                "astro.config.mjs keeps `base` while {domain} serves from the root"
            );
            for (file, text) in docs_sources() {
                assert!(
                    !text.contains("/furca/"),
                    "{file} links to `/furca/...`, a path {domain} does not serve"
                );
            }
            format!("https://{domain}/")
        }
        None => {
            assert_eq!(
                site, "https://lacodda.github.io",
                "no docs/public/CNAME, so the site must build for lacodda.github.io"
            );
            assert!(
                has_base,
                "a github.io project site needs `base`, or every asset resolves to the wrong path"
            );
            "https://lacodda.github.io/furca/".to_owned()
        }
    };

    let workspace = read("Cargo.toml");
    let homepage = workspace
        .lines()
        .find_map(|line| line.trim().strip_prefix("homepage"))
        .and_then(|rest| rest.trim().strip_prefix('='))
        .map(|value| value.trim().trim_matches('"').to_owned())
        .expect("[workspace.package] declares no homepage");
    assert_eq!(
        homepage, expected_home,
        "crates.io would send readers somewhere other than where the docs are served"
    );
}

/// Markdown and config sources of the docs site, with absolute URLs removed so
/// only site-relative paths remain.
fn docs_sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .file_name()
                .is_some_and(|name| name == "node_modules" || name == "dist" || name == ".astro")
            {
                continue;
            }
            if path.is_dir() {
                walk(&path, out);
            } else if path
                .extension()
                .is_some_and(|e| e == "md" || e == "mdx" || e == "mjs")
            {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let stripped = text
                    .split_whitespace()
                    .filter(|word| !word.contains("://"))
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push((path.display().to_string(), stripped));
            }
        }
    }
    let mut out = Vec::new();
    walk(&repo_root().join("docs"), &mut out);
    out
}

/// The subcommands the built CLI actually has, read from its own help.
fn cli_commands() -> Vec<String> {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_furca"))
        .arg("--help")
        .output()
        .expect("furca --help runs");
    let help = String::from_utf8(output.stdout).expect("utf-8 help");
    let commands: Vec<String> = help
        .lines()
        .skip_while(|line| !line.starts_with("Commands:"))
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
        .filter(|name| name != "help")
        .collect();
    assert!(
        !commands.is_empty(),
        "no commands parsed from `furca --help` — the scanner went blind:\n{help}"
    );
    commands
}

/// A command without a reference page does not exist for anyone reading the
/// docs; a page without a command documents something that is gone.
#[test]
fn every_command_has_a_reference_page_and_every_page_a_command() {
    let commands = cli_commands();
    let reference = repo_root().join("docs/src/content/docs/reference");
    for command in &commands {
        assert!(
            reference.join(format!("{command}.md")).exists(),
            "`furca {command}` has no page at docs/src/content/docs/reference/{command}.md"
        );
    }
    // And one page for what all of them share.
    let shared = reference.join("every-command.md");
    assert!(shared.exists());
    for entry in std::fs::read_dir(&reference).expect("reference dir") {
        let path = entry.expect("entry").path();
        if path == shared {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        assert!(
            commands.iter().any(|c| c == stem),
            "{} documents `furca {stem}`, which the CLI does not have",
            path.display()
        );
    }
}

/// Every `furca <command>` the README shows is one the CLI has.
#[test]
fn the_readme_shows_only_real_commands() {
    let commands = cli_commands();
    let readme = read("README.md");
    let mut shown = 0;
    for (at, _) in readme.match_indices("furca ") {
        // Only invocations in code: after a backtick, a prompt, or at the
        // start of a line in a shell block.
        let before = &readme[..at];
        let in_code = before.ends_with('`') || before.ends_with("$ ") || before.ends_with('\n');
        if !in_code {
            continue;
        }
        let word: String = readme[at + "furca ".len()..]
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == '-')
            .collect();
        if word.is_empty() {
            continue;
        }
        shown += 1;
        assert!(
            commands.contains(&word),
            "README.md shows `furca {word}`, which the CLI does not have"
        );
    }
    assert!(
        shown > 0,
        "README.md shows no furca command at all — the scanner went blind"
    );
}

/// The CLI is installed from the release by the two scripts and nothing
/// else: no page tells anyone to `cargo install` it, the crate cannot be
/// published, and the publish workflow publishes exactly the libraries
/// `release.toml` lists - the run waits for each of them in its registry.
#[test]
fn the_cli_is_installed_by_the_scripts_only() {
    for page in ["README.md", "docs/src/content/docs/getting-started.md"] {
        let text = read(page);
        for line in ["tools/install.ps1 | iex", "tools/install.sh | sh"] {
            assert!(text.contains(line), "{page} does not show `{line}`");
        }
        assert!(
            !text.contains("cargo install"),
            "{page} tells someone to `cargo install` furca; it is installed by the scripts"
        );
    }

    let manifest = read("crates/furca-cli/Cargo.toml");
    assert!(
        manifest.lines().any(|l| l.trim() == "publish = false"),
        "crates/furca-cli/Cargo.toml allows publishing the CLI"
    );

    let config = furca_release::Config::load(&repo_root()).expect("release.toml reads");
    let listed: Vec<&str> = config.package.iter().map(|p| p.name.as_str()).collect();
    let publish = read(".github/workflows/publish.yml");
    let mut published: Vec<&str> = publish
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("for crate in ")
                .and_then(|rest| rest.strip_suffix("; do"))
        })
        .expect("publish.yml has no `for crate in ...; do` loop - the scanner went blind")
        .split_whitespace()
        .collect();
    // At a version of its own, which a release of furca does not move and so
    // does not check: docs/adr/0033.
    let own = published.pop();
    assert_eq!(own, Some("lacodda-update"));
    assert_eq!(
        published, listed,
        "publish.yml publishes other crates than release.toml lists"
    );
}

/// CI puts the release out itself, once everything in it is green - and a job
/// it does not wait for could be red without anybody knowing.
#[test]
fn the_release_waits_for_every_job_of_ci() {
    let ci = read(".github/workflows/ci.yml");
    let jobs: Vec<&str> = ci
        .split_once("\njobs:\n")
        .expect("ci.yml has jobs")
        .1
        .lines()
        .filter_map(|line| line.strip_prefix("  ")?.strip_suffix(':'))
        .filter(|name| !name.starts_with([' ', '#']))
        .collect();
    let (others, publish) = jobs.split_at(jobs.len() - 1);
    assert_eq!(publish, ["publish"], "the release is the last job");
    let waited: Vec<&str> = ci
        .split_once("\n  publish:\n")
        .expect("the last job's own lines")
        .1
        .lines()
        .find_map(|line| line.strip_prefix("    needs: [")?.strip_suffix(']'))
        .expect("publish names what it waits for")
        .split(", ")
        .collect();
    assert_eq!(waited, others);
}

/// The installers unpack the folder the release packs.
#[test]
fn the_installers_unpack_what_the_release_packs() {
    let ci = read(".github/workflows/ci.yml");
    assert!(
        ci.contains(r#"name="furca-$TAG-$TARGET""#),
        "ci.yml no longer packs a `furca-<tag>-<target>` folder"
    );
    for target in [
        "x86_64-pc-windows-msvc",
        "x86_64-unknown-linux-musl",
        "aarch64-apple-darwin",
    ] {
        assert!(
            ci.contains(&format!("target={target} ;;")),
            "ci.yml does not build {target}"
        );
    }
    let ps1 = read("tools/install.ps1");
    assert!(
        ps1.contains(r#"$name = "furca-$tag-x86_64-pc-windows-msvc""#)
            && ps1.contains(r#"Join-Path $tmp "$name\furca.exe""#),
        "install.ps1 does not look for furca-<tag>-<target>\\furca.exe"
    );
    let sh = read("tools/install.sh");
    assert!(
        sh.contains(r#"NAME="furca-$TAG-$TARGET""#) && sh.contains(r#""$TMP/$NAME/furca""#),
        "install.sh does not look for furca-<tag>-<target>/furca"
    );
}
