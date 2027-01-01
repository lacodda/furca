//! A newer furca: whether there is one, what it brings, and putting it in this
//! one's place.
//!
//! The work is the line's crate `lacodda-update` (docs/adr/0033); here is what
//! it has to know of furca, and the commands the page asks it by. Nothing is
//! installed unasked: the page looks once a day, and a press does the rest.

use std::path::{Path, PathBuf};

// Under the names the page knows them by: a standing here is a branch's as well.
use lacodda_update::{
    Channel as UpdateChannel, Offer as UpdateOffer, Program, Progress as UpdateProgress,
    Standing as UpdateStanding, Updater,
};
use tauri::ipc;
use tauri::{AppHandle, State};

/// What the updater keeps: the channel, and what was heard.
const FILE: &str = "updates.json";

const PROGRAM: Program = Program {
    name: "furca",
    releases: "https://github.com/lacodda/furca/releases",
    variable: "FURCA_RELEASES",
    command,
};

/// The line that installs the window: an early build by its tag, and with none
/// the newest finished version.
fn command(early: Option<&str>) -> String {
    const TOOLS: &str = "https://raw.githubusercontent.com/lacodda/furca/main/tools";
    match (cfg!(windows), early) {
        (true, None) => format!("irm {TOOLS}/install-window.ps1 | iex"),
        (true, Some(tag)) => {
            format!("$env:FURCA_VERSION='{tag}'; irm {TOOLS}/install-window.ps1 | iex")
        }
        (false, None) => format!("curl -fsSL {TOOLS}/install-window.sh | sh"),
        (false, Some(tag)) => {
            format!("curl -fsSL {TOOLS}/install-window.sh | FURCA_VERSION={tag} sh")
        }
    }
}

/// The updater, keeping what it hears in `dir`. What the window itself keeps is
/// in `state`.
pub fn updater(dir: Option<PathBuf>, state: PathBuf) -> Updater {
    Updater::new(PROGRAM, dir.map(|dir| dir.join(FILE)), move |current| {
        copy_before_alpha(&state, current)
    })
}

/// What is known of a newer version, without asking anybody.
#[tauri::command]
pub async fn update_standing(
    app: AppHandle,
    updater: State<'_, Updater>,
) -> Result<UpdateStanding, String> {
    Ok(updater.standing(&app))
}

/// Looks for a newer version: now when `asked`, and otherwise once a day.
#[tauri::command]
pub async fn update_look(
    app: AppHandle,
    updater: State<'_, Updater>,
    asked: bool,
) -> Result<UpdateStanding, String> {
    updater.look(&app, asked).await.map_err(|e| e.to_string())
}

/// Follows another channel from now on.
#[tauri::command]
pub async fn update_follow(
    app: AppHandle,
    updater: State<'_, Updater>,
    channel: UpdateChannel,
) -> Result<UpdateStanding, String> {
    Ok(updater.follow(&app, channel))
}

/// Looks by itself once a day from now on, or only when asked.
#[tauri::command]
pub async fn update_daily(
    app: AppHandle,
    updater: State<'_, Updater>,
    daily: bool,
) -> Result<UpdateStanding, String> {
    Ok(updater.look_daily(&app, daily))
}

/// What the newer version brings, and every one before it that was missed.
#[tauri::command]
pub async fn update_offer(
    app: AppHandle,
    updater: State<'_, Updater>,
) -> Result<UpdateOffer, String> {
    updater.offer(&app).await.map_err(|e| e.to_string())
}

/// Brings the newer version down and holds it to its signature. Nothing of this
/// one has changed when it returns.
#[tauri::command]
pub async fn update_bring(
    app: AppHandle,
    updater: State<'_, Updater>,
    progress: ipc::Channel<UpdateProgress>,
) -> Result<(), String> {
    let window = app.clone();
    let leaving = move || {
        // Let go of first: the new one would find a furca open, hand over to it
        // and end, and then this one would end as well.
        tauri_plugin_single_instance::destroy(&window);
    };
    updater
        .bring(&app, leaving, move |far| {
            // A page that stopped listening stops nothing.
            let _ = progress.send(far);
        })
        .await
        .map_err(|e| e.to_string())
}

/// Puts what was brought down in this one's place and starts it: on success this
/// does not return.
#[tauri::command]
pub async fn update_install(app: AppHandle, updater: State<'_, Updater>) -> Result<(), String> {
    updater.install(&app).await.map_err(|e| e.to_string())
}

/// Copies what a finished furca keeps before the first early build reads it: the
/// tabs, the sessions, the panes. The way back from an early build is this copy.
fn copy_before_alpha(dir: &Path, current: &str) -> std::io::Result<()> {
    let from = dir.join(crate::state::FILE);
    if !from.exists() {
        return Ok(());
    }
    let to = dir.join(format!("before-alpha-{current}"));
    std::fs::create_dir_all(&to)?;
    std::fs::copy(&from, to.join(crate::state::FILE)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_copied_before_the_first_early_build() {
        let dir = tempfile::tempdir().expect("a directory");
        // A furca that was never used has nothing to go back to.
        copy_before_alpha(dir.path(), "0.24.0").expect("nothing to copy");
        assert!(!dir.path().join("before-alpha-0.24.0").exists());

        std::fs::write(dir.path().join("state.json"), "{}").expect("it writes");
        copy_before_alpha(dir.path(), "0.24.0").expect("it copies");
        let copy = dir.path().join("before-alpha-0.24.0/state.json");
        assert_eq!(std::fs::read_to_string(copy).expect("it is there"), "{}");
    }

    /// The command a copy that does not replace itself shows is one this
    /// repository has.
    #[test]
    fn the_command_shown_is_an_installer_of_this_repository() {
        let early = command(Some("v1.0.0-alpha.2"));
        assert!(early.contains("FURCA_VERSION"), "{early}");
        assert!(early.contains("v1.0.0-alpha.2"), "{early}");
        for shown in [command(None), early] {
            let file = shown
                .split("/main/")
                .nth(1)
                .and_then(|rest| rest.split(' ').next())
                .expect("a file of the repository");
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("the root");
            let installer = std::fs::read_to_string(root.join(file)).expect("the installer");
            assert!(installer.contains("FURCA_VERSION"), "{file}");
        }
    }
}
