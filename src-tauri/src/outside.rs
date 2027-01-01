//! What opens beside the window, on the repository in front: a terminal, and
//! the system's file manager.
//!
//! Neither is asked anything and neither is waited for. The terminal is the one
//! the system would open - Windows Terminal with the profile the person set up,
//! the one `TERMINAL` names on Linux - and it starts in the repository, with
//! whatever shell it starts by itself.

use std::ffi::{OsStr, OsString};
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::commands::off_thread;

/// A terminal to try: the program, and what it is told to start in the
/// repository. Every one is started in the repository's directory too, which is
/// all most of them need.
#[derive(Debug, PartialEq, Eq)]
struct Terminal {
    program: OsString,
    args: Vec<OsString>,
    /// Whether it is a console program, which has no window unless it is given
    /// one: Windows' own command interpreter.
    console: bool,
}

impl Terminal {
    fn new(program: impl Into<OsString>, args: &[&OsStr]) -> Self {
        Self {
            program: program.into(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            console: false,
        }
    }
}

/// The terminals to try on this system, the first that is installed wins.
/// `named` is a variable of the environment, if it is set.
fn terminals(at: &Path, named: impl Fn(&str) -> Option<OsString>) -> Vec<Terminal> {
    let at = at.as_os_str();
    if cfg!(windows) {
        // `.` and not the path: `wt` splits what it is given at every `;`,
        // which a directory may have in its name.
        let interpreter = named("ComSpec").unwrap_or_else(|| "cmd.exe".into());
        vec![
            Terminal::new("wt.exe", &["-d".as_ref(), ".".as_ref()]),
            Terminal {
                console: true,
                ..Terminal::new(interpreter, &[])
            },
        ]
    } else if cfg!(target_os = "macos") {
        vec![Terminal::new(
            "open",
            &["-a".as_ref(), "Terminal".as_ref(), at],
        )]
    } else {
        // One program of these keeps running for every window it has, and
        // starts a new one where it was first started unless it is told where.
        let told = |flag: &str| {
            let mut whole = OsString::from(flag);
            whole.push(at);
            whole
        };
        let mut known: Vec<Terminal> = named("TERMINAL")
            .filter(|name| !name.is_empty())
            .map(|name| Terminal::new(name, &[]))
            .into_iter()
            .collect();
        known.extend([
            Terminal::new("xdg-terminal-exec", &[]),
            Terminal::new("x-terminal-emulator", &[]),
            Terminal::new("gnome-terminal", &[&told("--working-directory=")]),
            Terminal::new("kgx", &[&told("--working-directory=")]),
            Terminal::new(
                "ptyxis",
                &["--new-window".as_ref(), &told("--working-directory=")],
            ),
            Terminal::new("konsole", &["--workdir".as_ref(), at]),
            Terminal::new("xfce4-terminal", &[&told("--working-directory=")]),
            Terminal::new("kitty", &[]),
            Terminal::new("alacritty", &[]),
            Terminal::new("foot", &[]),
            Terminal::new("wezterm", &["start".as_ref(), "--cwd".as_ref(), at]),
            Terminal::new("xterm", &[]),
        ]);
        known
    }
}

/// Starts the first of `terminals` that is installed, in `at`.
fn start(terminals: &[Terminal], at: &Path) -> Result<(), String> {
    if !at.is_dir() {
        return Err(format!("{} is not there any more", at.display()));
    }
    for terminal in terminals {
        let mut command = Command::new(&terminal.program);
        command.args(&terminal.args).current_dir(at);
        if terminal.console {
            own_console(&mut command);
        } else {
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        }
        match command.spawn() {
            Ok(mut child) => {
                // Waited for on a thread of its own: a terminal closed hours
                // later would otherwise stay in the system's list of processes
                // for as long as the window is open.
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "{} did not start: {error}",
                    terminal.program.to_string_lossy()
                ));
            }
        }
    }
    Err(missing(terminals))
}

/// What is said where none of them is installed.
fn missing(terminals: &[Terminal]) -> String {
    let names: Vec<_> = terminals
        .iter()
        .map(|terminal| terminal.program.to_string_lossy())
        .collect();
    let advice = if cfg!(any(windows, target_os = "macos")) {
        ""
    } else {
        "; set TERMINAL to the one you use"
    };
    format!("no terminal found: looked for {}{advice}", names.join(", "))
}

/// A console program started by one that has no console gets a window of its
/// own only when it is asked for.
#[cfg(windows)]
fn own_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x10;
    command.creation_flags(CREATE_NEW_CONSOLE);
}

#[cfg(not(windows))]
fn own_console(_: &mut Command) {}

/// Opens a terminal in the repository at `path`.
#[tauri::command]
pub async fn open_terminal(path: String) -> Result<(), String> {
    off_thread(move || {
        let at = Path::new(&path);
        start(&terminals(at, |name| std::env::var_os(name)), at)
    })
    .await
}

/// Opens the repository at `path` in the system's file manager.
#[tauri::command]
pub async fn open_folder(path: String) -> Result<(), String> {
    off_thread(move || {
        if !Path::new(&path).is_dir() {
            return Err(format!("{path} is not there any more"));
        }
        tauri_plugin_opener::open_path(&path, None::<&str>)
            .map_err(|e| format!("the file manager did not open: {e}"))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing(_: &str) -> Option<OsString> {
        None
    }

    #[test]
    fn a_directory_that_is_gone_starts_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        let gone = dir.path().join("gone");
        let said = start(&terminals(&gone, nothing), &gone).unwrap_err();
        assert!(said.contains("is not there any more"), "{said}");
    }

    #[test]
    fn a_terminal_that_is_not_installed_gives_way_to_the_next() {
        let dir = tempfile::tempdir().expect("temp dir");
        let missing = Terminal::new("furca-no-such-terminal", &[]);
        let said = start(&[missing], dir.path()).unwrap_err();
        assert!(
            said.contains("no terminal found: looked for furca-no-such-terminal"),
            "{said}"
        );

        // The next one is the tests' own program, told to run nothing.
        let here = std::env::current_exe().expect("this program");
        let next = [
            Terminal::new("furca-no-such-terminal", &[]),
            Terminal::new(here, &["--list".as_ref()]),
        ];
        assert_eq!(start(&next, dir.path()), Ok(()));
    }

    #[cfg(windows)]
    #[test]
    fn windows_terminal_is_asked_first_and_never_given_the_path() {
        let at = Path::new(r"C:\repos\a;b");
        let found = terminals(at, |name| {
            (name == "ComSpec").then(|| r"C:\Windows\system32\cmd.exe".into())
        });
        let programs: Vec<_> = found.iter().map(|each| each.program.to_str()).collect();
        assert_eq!(
            programs,
            [Some("wt.exe"), Some(r"C:\Windows\system32\cmd.exe")]
        );
        assert!(found[1].console, "a window of its own");
        for each in &found {
            assert!(!each.args.contains(&at.as_os_str().to_owned()), "{each:?}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_terminal_the_person_named_comes_first() {
        let at = Path::new("/repos/a");
        let named = terminals(at, |name| (name == "TERMINAL").then(|| "mine".into()));
        assert_eq!(named[0], Terminal::new("mine", &[]));
        let empty = terminals(at, |_| Some("".into()));
        assert_eq!(empty, terminals(at, nothing), "set to nothing is not set");
    }
}
