//! Installing a release with the repository's own installer, and proving
//! what got installed.
//!
//! The installers are the line's pair: `tools/install.ps1` on Windows and
//! `tools/install.sh` elsewhere, pinned to a tag by `{APP}_VERSION`. What
//! they did is not taken on their word. The binary the PATH finds - or the
//! one in the directory installed into - has to print the version, hash the
//! same as the binary inside the release page's archive for this machine's
//! target, and so does every alias next to it. A version alone proves
//! little: a local build of the same number prints the same.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use semver::Version;
use sha2::{Digest, Sha256};

use crate::config;
use crate::hosting::Forge;
use crate::plan::{Check, Status};

/// The target this furca was built for: the archive the proof downloads is
/// the one built for the same machine.
pub const TARGET: &str = env!("FURCA_RELEASE_TARGET");

/// The installers, relative to the root: the line's standard pair.
pub const INSTALLERS: [&str; 2] = ["tools/install.ps1", "tools/install.sh"];

/// What the steps after the tag ask of the machine they run on.
pub trait Machine {
    /// Runs `program` with `args` from `dir`, `env` added to its
    /// environment, its output on the terminal. The exit code; `None` when
    /// it was killed. `ErrorKind::NotFound` when there is no such program.
    fn run(
        &self,
        program: &str,
        args: &[&str],
        dir: &Path,
        env: &[(String, String)],
    ) -> std::io::Result<Option<i32>>;

    /// Runs `line` through the shell from `dir`, its output on the terminal:
    /// a gate is watched while it runs. The exit code; `None` when it was
    /// killed.
    fn shell(&self, line: &str, dir: &Path) -> std::io::Result<Option<i32>>;

    /// The file the command `name` runs, as the PATH finds it.
    fn find(&self, name: &str) -> Option<PathBuf>;

    /// What `program --version` prints.
    fn version(&self, program: &Path) -> Result<String, String>;
}

/// Where the programs a [`Local`] machine runs print.
#[derive(Clone)]
pub enum Output {
    /// On the terminal.
    Terminal,
    /// On standard error, standard output included: for a caller whose
    /// standard output is one document.
    Stderr,
    /// To whoever shows them, a line at a time, from threads of their own: a
    /// window has no terminal. As a terminal would have shown them: a carriage
    /// return starts a line over, and the colours are gone.
    Lines(Arc<dyn Fn(&str) + Send + Sync>),
}

/// The machine this process runs on.
pub struct Local {
    pub output: Output,
}

impl Local {
    fn wait(&self, mut command: Command) -> std::io::Result<Option<i32>> {
        match &self.output {
            Output::Terminal => Ok(command.status()?.code()),
            Output::Stderr => {
                command.stdout(Stdio::from(std::io::stderr()));
                Ok(command.status()?.code())
            }
            Output::Lines(say) => printing(command, say),
        }
    }
}

impl Machine for Local {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        dir: &Path,
        env: &[(String, String)],
    ) -> std::io::Result<Option<i32>> {
        self.wait(command_for(program, args, dir, env))
    }

    fn shell(&self, line: &str, dir: &Path) -> std::io::Result<Option<i32>> {
        #[cfg(windows)]
        let (program, flag) = (
            std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into()),
            "/C",
        );
        #[cfg(not(windows))]
        let (program, flag) = (std::ffi::OsString::from("sh"), "-c");
        let mut command = Command::new(program);
        command.arg(flag).arg(line).current_dir(dir);
        self.wait(command)
    }

    fn find(&self, name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        let names = executable_names(name);
        std::env::split_paths(&path)
            .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
            .find(|candidate| candidate.is_file())
    }

    fn version(&self, program: &Path) -> Result<String, String> {
        let mut command = Command::new(program);
        command.arg("--version");
        no_window(&mut command);
        let output = command
            .output()
            .map_err(|e| format!("{} did not start: {e}", program.display()))?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if output.status.success() {
            Ok(text)
        } else {
            Err(format!(
                "{} --version exited {}",
                program.display(),
                output
                    .status
                    .code()
                    .map_or("by a signal".to_owned(), |c| c.to_string())
            ))
        }
    }
}

/// `program` with its arguments, its directory and what is added to its
/// environment.
///
/// Windows PowerShell does not get this process's `PSModulePath`. Started from
/// a terminal of PowerShell 7, furca carries that one's, and 5.1 then loads
/// modules written for another .NET: `Expand-Archive` and `Get-FileHash` fail
/// on calls it does not have. Without the variable it makes its own from the
/// registry - what `pwsh` itself does when it starts `powershell`.
fn command_for(program: &str, args: &[&str], dir: &Path, env: &[(String, String)]) -> Command {
    let mut command = Command::new(program);
    command.args(args).current_dir(dir);
    if program == WINDOWS_POWERSHELL {
        command.env_remove("PSModulePath");
    }
    for (key, value) in env {
        command.env(key, value);
    }
    command
}

/// The PowerShell every Windows has, which runs the installers.
const WINDOWS_POWERSHELL: &str = "powershell";

/// How long a program's pipes may stay open once it has exited: what it left
/// behind can hold them for as long as it lives, a compiler's server for one.
const PIPES_LINGER: Duration = Duration::from_secs(2);

/// Runs `command` to its end, what it prints going to `say`.
fn printing(
    mut command: Command,
    say: &Arc<dyn Fn(&str) + Send + Sync>,
) -> std::io::Result<Option<i32>> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut command);
    let mut child = command.spawn()?;
    let (done, finished) = mpsc::channel();
    let mut readers = 0;
    let mut reader = |pipe: Box<dyn Read + Send>| {
        let (say, done) = (say.clone(), done.clone());
        readers += 1;
        std::thread::spawn(move || {
            let mut pipe = BufReader::new(pipe);
            let mut line = Vec::new();
            while matches!(pipe.read_until(b'\n', &mut line), Ok(read) if read > 0) {
                say(&shown(&line));
                line.clear();
            }
            let _ = done.send(());
        });
    };
    if let Some(pipe) = child.stdout.take() {
        reader(Box::new(pipe));
    }
    if let Some(pipe) = child.stderr.take() {
        reader(Box::new(pipe));
    }
    let status = child.wait()?;
    let until = Instant::now() + PIPES_LINGER;
    for _ in 0..readers {
        let left = until.saturating_duration_since(Instant::now());
        if finished.recv_timeout(left).is_err() {
            break;
        }
    }
    Ok(status.code())
}

/// A line of a program's output as a terminal would have shown it.
fn shown(line: &[u8]) -> String {
    let line = String::from_utf8_lossy(line);
    let line = line.trim_end_matches(['\r', '\n']);
    let line = line.rsplit('\r').next().unwrap_or(line);
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            // A control sequence, such as a colour: to its final byte.
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            // An operating system command, such as a window's title or a
            // link: to its terminator.
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Keeps a console program started from a window from being given a console
/// window of its own on Windows, a black box flashed over the window. For a
/// program whose output is captured or piped.
pub(crate) fn no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// `CREATE_NO_WINDOW`, from the Windows process creation flags.
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// The file names a command `name` may have here: `name.exe` and the other
/// PATHEXT extensions on Windows, `name` elsewhere.
fn executable_names(name: &str) -> Vec<String> {
    if cfg!(windows) {
        let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_owned());
        extensions
            .split(';')
            .filter(|e| !e.is_empty())
            .map(|e| format!("{name}{}", e.to_ascii_lowercase()))
            .collect()
    } else {
        vec![name.to_owned()]
    }
}

/// The name of a binary file here: `name.exe` on Windows.
pub(crate) fn binary_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

/// The prefix of an installer's environment: `FURCA` for `furca`, so
/// `FURCA_VERSION`, `FURCA_INSTALL_DIR`, `FURCA_NO_PATH`.
pub(crate) fn env_prefix(bin: &str) -> String {
    bin.to_ascii_uppercase().replace('-', "_")
}

/// Where the installed program is looked for.
#[derive(Debug, Clone, Copy)]
pub enum InstallTo<'a> {
    /// The owner's own place, found through the PATH.
    Owner,
    /// A directory of the caller's, which the installer is told to install
    /// into and to leave off the PATH.
    Dir(&'a Path),
}

/// One install to make and prove.
pub(crate) struct Order<'a> {
    pub root: &'a Path,
    /// The program the installer puts in place.
    pub bin: &'a str,
    /// The other names it answers to, installed next to it.
    pub aliases: &'a [String],
    /// The file of the release page that holds the program, by target, where
    /// its name does not say.
    pub files: &'a BTreeMap<String, String>,
    pub tag: &'a str,
    pub version: &'a Version,
    pub into: InstallTo<'a>,
}

/// Runs the repository's installer for the order's tag and proves what it
/// installed. Every check is returned; the first that fails ends the list.
pub(crate) fn install(
    order: &Order,
    forge: &dyn Forge,
    machine: &dyn Machine,
    say: &mut dyn FnMut(&str),
) -> Vec<Check> {
    let Order {
        root,
        bin,
        aliases,
        files,
        tag,
        version,
        into,
    } = *order;
    let mut checks = Vec::new();
    let (program, args, installer): (&str, Vec<String>, &str) = if cfg!(windows) {
        let script = root.join(INSTALLERS[0]);
        (
            WINDOWS_POWERSHELL,
            vec![
                "-NoProfile".to_owned(),
                "-ExecutionPolicy".to_owned(),
                "Bypass".to_owned(),
                "-File".to_owned(),
                script.display().to_string(),
            ],
            INSTALLERS[0],
        )
    } else {
        let script = root.join(INSTALLERS[1]);
        ("sh", vec![script.display().to_string()], INSTALLERS[1])
    };
    if !root.join(installer).is_file() {
        // Only a product with no build for this system has none: release.toml
        // is refused otherwise.
        checks.push(fail(
            "installer",
            format!("there is no {installer}: {tag} has no build for this system"),
            Vec::new(),
        ));
        return checks;
    }
    let prefix = env_prefix(bin);
    let mut env = vec![(format!("{prefix}_VERSION"), tag.to_owned())];
    if let InstallTo::Dir(dir) = into {
        env.push((format!("{prefix}_INSTALL_DIR"), dir.display().to_string()));
        env.push((format!("{prefix}_NO_PATH"), "1".to_owned()));
    }
    say(&format!("{installer} for {tag}"));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = machine.run(program, &args, root, &env);
    let exit = match ran {
        Ok(Some(0)) => None,
        Ok(Some(code)) => Some(format!("exited {code}")),
        Ok(None) => Some("was stopped".to_owned()),
        Err(error) => Some(format!("did not start: {error}")),
    };
    if let Some(exit) = exit {
        checks.push(fail("installer", format!("{installer} {exit}"), Vec::new()));
        return checks;
    }
    checks.push(pass("installer", format!("{installer} installed {tag}")));

    // Where the program and its aliases are now.
    let locate = |name: &str| -> Option<PathBuf> {
        match into {
            InstallTo::Owner => machine.find(name),
            InstallTo::Dir(dir) => Some(dir.join(binary_name(name))).filter(|p| p.is_file()),
        }
    };
    let Some(path) = locate(bin) else {
        let summary = match into {
            InstallTo::Owner => format!(
                "`{bin}` is not on the PATH: open a new terminal if the installer just added its directory, then resume"
            ),
            InstallTo::Dir(dir) => format!(
                "the installer put no {} in {}",
                binary_name(bin),
                dir.display()
            ),
        };
        checks.push(fail("found", summary, Vec::new()));
        return checks;
    };
    checks.push(pass("found", path.display().to_string()));

    let said = machine.version(&path);
    match &said {
        Ok(text) if says_version(text, version) => {
            checks.push(pass("version", format!("{} says `{text}`", path.display())));
        }
        Ok(text) => {
            checks.push(fail(
                "version",
                format!("{} says `{text}`, not {version}", path.display()),
                vec!["another copy earlier on the PATH, or an installer that ignores its pinned version".to_owned()],
            ));
            return checks;
        }
        Err(why) => {
            checks.push(fail("version", why.clone(), Vec::new()));
            return checks;
        }
    }

    let installed = match sha256_of(&path) {
        Ok(hash) => hash,
        Err(why) => {
            checks.push(fail("build", why, Vec::new()));
            return checks;
        }
    };
    say(&format!(
        "comparing {} with the release's own build",
        path.display()
    ));
    let named = files
        .get(TARGET)
        .map(|file| config::filled(file, tag, version));
    match released_build(forge, tag, bin, named.as_deref()) {
        Ok(Some((asset, hash))) if hash == installed => checks.push(Check {
            name: "build",
            status: Status::Pass,
            summary: format!("the release's own build, as in {asset}"),
            details: vec![format!("sha256 {installed}")],
        }),
        Ok(Some((asset, hash))) => {
            checks.push(fail(
                "build",
                format!("{} is not the build in {asset}", path.display()),
                vec![
                    format!("installed sha256 {installed}"),
                    format!("released  sha256 {hash}"),
                ],
            ));
            return checks;
        }
        Ok(None) => {
            let summary = match &named {
                Some(file) => format!(
                    "`{file}`, the file `post.install.files` names for {TARGET}, is not on the release page of {tag} or has no {bin} in it"
                ),
                None => format!(
                    "the release page of {tag} has no archive for {TARGET} with {bin} in it"
                ),
            };
            checks.push(fail("build", summary, Vec::new()));
            return checks;
        }
        Err(why) => {
            checks.push(fail("build", why, Vec::new()));
            return checks;
        }
    }

    if aliases.is_empty() {
        return checks;
    }
    let mut wrong = Vec::new();
    for alias in aliases {
        match locate(alias) {
            None => wrong.push(format!("`{alias}` is not there")),
            Some(found) => match sha256_of(&found) {
                Ok(hash) if hash == installed => {}
                Ok(_) => wrong.push(format!(
                    "{} is another build than {}",
                    found.display(),
                    path.display()
                )),
                Err(why) => wrong.push(why),
            },
        }
    }
    checks.push(if wrong.is_empty() {
        pass(
            "aliases",
            format!("{} answer with the same build", aliases.join(", ")),
        )
    } else {
        fail("aliases", "an alias lags behind".to_owned(), wrong)
    });
    checks
}

/// Whether `--version` output names `version`: as a word of its own,
/// `1.2.3` or `v1.2.3`.
fn says_version(text: &str, version: &Version) -> bool {
    let want = version.to_string();
    text.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ',')
        .any(|word| word.strip_prefix('v').unwrap_or(word) == want)
}

/// The SHA-256 of the program `bin` in the file of the release page that holds
/// it for this machine's target, and the file's name: the one `named`, or else
/// an archive with the target in its name. `None` when no such file holds it.
fn released_build(
    forge: &dyn Forge,
    tag: &str,
    bin: &str,
    named: Option<&str>,
) -> Result<Option<(String, String)>, String> {
    let page = forge
        .page(tag)?
        .ok_or_else(|| format!("{tag} has no release page"))?;
    if let Some(file) = named {
        if !page.assets.iter().any(|asset| asset == file) {
            return Ok(None);
        }
        return program_in(forge, tag, file, bin);
    }
    let archives = page
        .assets
        .iter()
        .filter(|a| a.contains(TARGET) && archive_kind(a).is_some());
    for asset in archives {
        if let Some(found) = program_in(forge, tag, asset, bin)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// The name and the SHA-256 of the program `bin` in the release's file `asset`:
/// inside it when it is an archive, the file itself when it is not.
fn program_in(
    forge: &dyn Forge,
    tag: &str,
    asset: &str,
    bin: &str,
) -> Result<Option<(String, String)>, String> {
    let bytes = forge.download(tag, asset)?;
    if archive_kind(asset).is_none() {
        return Ok(Some((asset.to_owned(), hex_sha256(&bytes))));
    }
    let dir = tempfile::tempdir().map_err(|e| format!("no temp directory: {e}"))?;
    let file = dir.path().join(asset);
    std::fs::write(&file, bytes).map_err(|e| format!("could not keep {asset}: {e}"))?;
    let out = dir.path().join("unpacked");
    std::fs::create_dir(&out).map_err(|e| format!("no temp directory: {e}"))?;
    unpack(&file, &out)?;
    match find_file(&out, &binary_name(bin)) {
        Some(found) => Ok(Some((asset.to_owned(), sha256_of(&found)?))),
        None => Ok(None),
    }
}

/// An archive the proof can open: a zip or a gzipped tar.
fn archive_kind(name: &str) -> Option<&'static str> {
    if name.ends_with(".zip") {
        Some("zip")
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some("tar.gz")
    } else {
        None
    }
}

/// Unpacks `archive` into `into` with the system's own tools, as the
/// installers do: Windows' `tar` (bsdtar, which reads zip as well), `tar`
/// elsewhere and `unzip` for a zip there.
pub(crate) fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let zip = archive_kind(&archive.to_string_lossy()) == Some("zip");
    let mut command = if cfg!(windows) {
        // Git Bash puts its GNU tar first on the PATH, and it reads `C:` as
        // a remote host: Windows' own is called by its full path.
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut command = Command::new(Path::new(&root).join("System32").join("tar.exe"));
        command.arg("-xf").arg(archive).arg("-C").arg(into);
        command
    } else if zip {
        let mut command = Command::new("unzip");
        command.arg("-q").arg(archive).arg("-d").arg(into);
        command
    } else {
        let mut command = Command::new("tar");
        command.arg("-xzf").arg(archive).arg("-C").arg(into);
        command
    };
    no_window(&mut command);
    let output = command
        .output()
        .map_err(|e| format!("could not unpack {}: {e}", archive.display()))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "could not unpack {}: {}",
            archive.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// The first file named `name` under `dir`, depth first.
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in &entries {
        let path = entry.path();
        if path.is_file() && entry.file_name().to_string_lossy() == name {
            return Some(path);
        }
    }
    entries
        .iter()
        .filter(|e| e.path().is_dir())
        .find_map(|e| find_file(&e.path(), name))
}

/// The SHA-256 of a file, in lower-case hex.
pub(crate) fn sha256_of(path: &Path) -> Result<String, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    Ok(hex_sha256(&bytes))
}

fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The target triples a text names - `x86_64-pc-windows-msvc`,
/// `aarch64-apple-darwin` - and the tails of ones it builds from a variable,
/// such as `$ARCH-unknown-linux-musl`, which come back as
/// `-unknown-linux-musl`.
pub(crate) fn targets(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let part = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    let mut found: Vec<String> = Vec::new();
    for vendor in ["-pc-", "-unknown-", "-apple-"] {
        let mut from = 0;
        while let Some(at) = text[from..].find(vendor) {
            let start = at + from;
            from = start + vendor.len();
            let mut left = start;
            while left > 0 && part(bytes[left - 1]) {
                left -= 1;
            }
            // The system, then an optional environment: two parts at most.
            let mut right = start + vendor.len();
            let mut parts = 0;
            while parts < 2 {
                let begin = right;
                while right < bytes.len() && part(bytes[right]) {
                    right += 1;
                }
                if right == begin {
                    break;
                }
                parts += 1;
                if right < bytes.len() && bytes[right] == b'-' && parts < 2 {
                    let next = right + 1;
                    if next < bytes.len() && part(bytes[next]) {
                        right = next;
                        continue;
                    }
                }
                break;
            }
            if parts == 0 {
                continue;
            }
            let triple = text[left..right].trim_end_matches('-').to_owned();
            if !found.contains(&triple) {
                found.push(triple);
            }
        }
    }
    found
}

fn pass(name: &'static str, summary: String) -> Check {
    Check {
        name,
        status: Status::Pass,
        summary,
        details: Vec::new(),
    }
}

fn fail(name: &'static str, summary: String, details: Vec<String>) -> Check {
    Check {
        name,
        status: Status::Fail,
        summary,
        details,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_output_reads_as_a_terminal_would_show_it() {
        assert_eq!(shown(b"plain\r\n"), "plain");
        assert_eq!(shown(b"plain"), "plain");
        assert_eq!(
            shown(b"\x1b[1m\x1b[32m   Compiling\x1b[0m furca\n"),
            "   Compiling furca"
        );
        // Progress drawn over itself leaves what was drawn last.
        assert_eq!(shown(b"10%\r50%\rdone\n"), "done");
        // A link and a title: the words stay, the commands go.
        assert_eq!(
            shown(b"\x1b]8;;https://a.b\x1b\\docs\x1b]8;;\x07 end\n"),
            "docs end"
        );
        assert_eq!(shown("caf\u{e9}\n".as_bytes()), "caf\u{e9}");
        assert_eq!(shown(b"\xff\n"), "\u{fffd}");
    }

    #[test]
    fn windows_powershell_is_started_without_the_module_path_of_another() {
        let dir = Path::new(".");
        let module_path = |program: &str| {
            command_for(program, &[], dir, &[("A".to_owned(), "1".to_owned())])
                .get_envs()
                .find(|(key, _)| *key == "PSModulePath")
                .map(|(_, value)| value.map(ToOwned::to_owned))
        };
        assert_eq!(module_path("powershell"), Some(None), "taken out");
        assert_eq!(module_path("sh"), None, "left as it is");
    }

    /// What the installers of the line do with it, in the real one.
    #[cfg(windows)]
    #[test]
    fn windows_powershell_finds_modules_of_its_own() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("a.txt"), "a").expect("write");
        let script = "$ErrorActionPreference = 'Stop'; Compress-Archive a.txt a.zip; Expand-Archive a.zip out; if ($env:PSModulePath -match 'powershell[\\\\_]7') { exit 7 }";
        let code = Local {
            output: Output::Stderr,
        }
        .run(
            WINDOWS_POWERSHELL,
            &["-NoProfile", "-Command", script],
            dir.path(),
            &[],
        )
        .expect("powershell starts");
        assert_eq!(code, Some(0));
        assert!(dir.path().join("out").join("a.txt").is_file());
    }

    /// One line per call, whichever stream it came on, and the exit code the
    /// program ended with.
    #[test]
    fn a_program_prints_to_whoever_shows_it() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard = lines.clone();
        let local = Local {
            output: Output::Lines(Arc::new(move |line: &str| {
                heard.lock().expect("not poisoned").push(line.to_owned());
            })),
        };
        let code = local
            .shell("echo out&& echo err>&2&& exit 3", dir.path())
            .expect("the shell starts");
        assert_eq!(code, Some(3));
        let mut lines = lines.lock().expect("not poisoned").clone();
        lines.sort();
        assert_eq!(lines, ["err", "out"]);
    }

    #[test]
    fn an_installer_names_its_targets_whole_or_by_their_tail() {
        let ps1 = r#"$name = "furca-$tag-x86_64-pc-windows-msvc"
$url = "https://example.com/$name.zip""#;
        assert_eq!(targets(ps1), ["x86_64-pc-windows-msvc"]);
        let sh = r#"case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) TARGET="x86_64-unknown-linux-gnu" ;;
    Darwin-arm64) TARGET="aarch64-apple-darwin" ;;
esac
URL="$BASE/$NAME.tar.gz"
LIBC="$ARCH-unknown-linux-musl""#;
        assert_eq!(
            targets(sh),
            [
                "x86_64-unknown-linux-gnu",
                "-unknown-linux-musl",
                "aarch64-apple-darwin"
            ]
        );
        assert!(targets("the pc-unknown words of prose").is_empty());
    }

    #[test]
    fn a_version_is_read_as_a_word_of_its_own() {
        let v = Version::new(0, 5, 0);
        assert!(says_version("furca 0.5.0", &v));
        assert!(says_version("turnout v0.5.0 (abc1234)", &v));
        assert!(!says_version("furca 0.5.01", &v));
        assert!(!says_version("furca 10.5.0", &v));
    }

    #[test]
    fn a_file_is_hashed_and_found_in_a_tree() {
        let dir = tempfile::tempdir().expect("temp dir");
        let nested = dir.path().join("demo-v1.0.0").join("bin");
        std::fs::create_dir_all(&nested).expect("dirs");
        std::fs::write(nested.join("demo"), b"abc").expect("write");
        let found = find_file(dir.path(), "demo").expect("found");
        assert_eq!(
            sha256_of(&found).expect("hashes"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(find_file(dir.path(), "other"), None);
        assert_eq!(env_prefix("kasl-server"), "KASL_SERVER");
    }
}
