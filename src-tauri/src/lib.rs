//! furca-desktop: the Tauri door onto furca-core. See
//! `docs/adr/0002-one-core-three-doors.md`.
//!
//! The window is the page's; this crate opens repositories, reads them for
//! it off the main thread, and remembers what was open (`state`).

pub mod commands;
pub mod commit;
pub mod details;
mod draft;
pub mod graph;
pub mod maintenance;
pub mod measure;
pub mod merge;
mod nooma;
pub mod outside;
pub mod rebase;
pub mod refs;
pub mod release;
pub mod remote;
pub mod stash;
pub mod state;
pub mod updates;
pub mod working;
pub mod worktrees;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::webview::{Color, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{Manager, PhysicalPosition, Theme};

/// Where the window keeps what it remembers, when the default is not wanted:
/// a measurement, a test, a live run on a copy. The webview's own profile
/// goes inside it too, so nothing of the person's is read or written.
const DATA: &str = "FURCA_DESKTOP_DATA";

/// The window's ground before the page has drawn anything, in the system's
/// theme: dowel's ground with furca's 6% tint, as the theme computes it and
/// as `index.html` writes it out. A window that came up in the other colour
/// would flash when the page arrives.
const DARK_GROUND: Color = Color(0x1d, 0x18, 0x1a, 0xff);
const LIGHT_GROUND: Color = Color(0xf5, 0xed, 0xed, 0xff);

/// The repositories a start of furca was asked to open: every argument that
/// is not a flag, as a path, relative to where it was started from.
fn paths(args: impl IntoIterator<Item = String>, cwd: &Path) -> Vec<PathBuf> {
    args.into_iter()
        .skip(1)
        .filter(|arg| !arg.starts_with('-'))
        .map(|arg| cwd.join(arg))
        .collect()
}

/// Build and run the desktop application.
pub fn run() {
    measure::start();
    // Measured from outside, the start splits here into what the system
    // takes to start the process, what Tauri takes to build the app, and
    // what its event loop takes to come up (`built` to `setup`).
    measure::mark("run");
    let chosen = std::env::var_os(DATA).map(PathBuf::from);
    let mut builder = tauri::Builder::default();
    // One window per data directory: two windows on one store would each
    // save its own tabs over the other's. A second start hands its paths to
    // the window already open and brings that window forward. A run on a
    // chosen directory - a measurement, a test - is a store of its own and
    // neither absorbs the person's window nor is absorbed by it; the plugin
    // knows the app only by its identifier, so it stays out of such a run.
    if chosen.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            let paths = paths(args, Path::new(&cwd));
            if !paths.is_empty() {
                let app = app.clone();
                std::thread::spawn(move || {
                    app.state::<commands::Store>()
                        .open_from_outside(&app, &paths);
                });
            }
        }));
    }
    let app = builder
        // macOS's menu bar gets Tauri's default menu once the window is on
        // the screen (below) rather than while the app is built: building
        // the app is a tenth of a second there, against six milliseconds on
        // Windows, and a click waits to see the window, not the menu bar.
        .enable_macos_default_menu(false)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            measure::mark("setup");
            let dir = match &chosen {
                Some(dir) => dir.clone(),
                None => app.path().app_data_dir()?,
            };
            let store = commands::Store {
                state: Mutex::new(state::load(&dir)),
                dir: dir.clone(),
            };
            // `furca-desktop PATH` opens PATH, in front of what was open.
            let asked = paths(std::env::args(), &std::env::current_dir()?);
            if !asked.is_empty()
                && let Ok(opened) = store.open_paths(app.handle(), &asked)
            {
                for failed in opened.failed {
                    eprintln!("furca: {}: {}", failed.path, failed.reason);
                }
            }
            let graphs = graph::Graphs::default();
            let (early, zoom) = match store.state.lock() {
                Ok(state) => {
                    graphs.begin_early(&state);
                    (commands::Early::start(&state), state.zoom)
                }
                Err(_) => (commands::Early::default(), state::Zoom::default()),
            };
            app.manage(store);
            app.manage(early);
            app.manage(graphs);
            app.manage(working::Watched::default());
            app.manage(release::Releases::default());
            app.manage(commit::Console::default());
            // Which version is installed is a fact about this machine, so what
            // is known of a newer one does not roam with the profile.
            let local = match &chosen {
                Some(dir) => Some(dir.clone()),
                None => app.path().app_local_data_dir().ok(),
            };
            app.manage(updates::updater(local, dir.clone()));
            commit::listen(app.handle());

            // The window is on the screen before its webview is (ADR 0011):
            // the webview takes some 350 ms to start, and a window that waits
            // for it is a click that seems to do nothing. So the window is
            // made first, in the ground of the system's theme, shown, and the
            // webview is put in it after. The window is described in
            // tauri.conf.json and made here, so a chosen data directory can
            // hold the webview's profile as well.
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .cloned()
                .ok_or("tauri.conf.json describes no `main` window")?;
            let window = WindowBuilder::from_config(app.handle(), &config)?.build()?;
            let ground = match window.theme() {
                Ok(Theme::Light) => LIGHT_GROUND,
                _ => DARK_GROUND,
            };
            window.set_background_color(Some(ground))?;
            window.show()?;
            measure::mark("shown");
            // The same menu Tauri would have made, Edit and its keys with it:
            // a webview on macOS copies and pastes through the menu bar.
            // Compiled on every system, so a build on any of them checks it.
            if cfg!(target_os = "macos") {
                app.set_menu(tauri::menu::Menu::default(app.handle())?)?;
            }

            let mut webview = WebviewBuilder::from_config(&config)
                .auto_resize()
                .background_color(ground);
            if chosen.is_some() {
                webview = webview.data_directory(dir.join("webview"));
            }
            if let Some(script) = measure::page_script() {
                webview = webview.initialization_script(script);
            }
            let webview =
                window.add_child(webview, PhysicalPosition::new(0, 0), window.inner_size()?)?;
            // Before the page is read, so it is laid out once, at its size.
            if zoom != state::Zoom::default() {
                webview.set_zoom(zoom.factor())?;
            }
            measure::mark("window");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::window_state,
            commands::open_tab,
            commands::close_tab,
            commands::activate_tab,
            commands::move_tab,
            commands::save_session,
            commands::open_session,
            commands::delete_session,
            commands::set_layout,
            commands::set_zoom,
            commands::line,
            commands::open_line,
            commands::sidebar,
            commands::standing,
            commands::maintain,
            graph::graph,
            graph::graph_rows,
            graph::graph_position,
            graph::graph_find,
            graph::forget_graph,
            details::details,
            details::file_diff,
            details::file_log,
            details::blame,
            details::tracked_files,
            outside::open_terminal,
            outside::open_folder,
            working::watch_working_copy,
            release::release_state,
            release::release_plan,
            release::release_run,
            commit::stage_paths,
            commit::stage_list,
            commit::unstage_paths,
            commit::unstage_all,
            commit::stage_lines,
            commit::unstage_lines,
            commit::discard_lines,
            commit::discard_paths,
            commit::discard_list,
            stash::stash_push,
            stash::stash_act,
            remote::fetch,
            remote::pull,
            remote::push,
            remote::remote_add,
            remote::remote_edit,
            remote::remote_remove,
            remote::remote_prune,
            refs::checkout,
            refs::checkout_detached,
            refs::branch_create,
            refs::branch_rename,
            refs::branch_lost,
            refs::branch_delete,
            refs::remote_branch_lost,
            refs::remote_branch_delete,
            refs::branch_follow,
            refs::tag_create,
            refs::tag_push,
            refs::tag_delete,
            worktrees::tasks,
            worktrees::start_look,
            worktrees::start,
            worktrees::worktree_losses,
            worktrees::worktree_remove,
            worktrees::submodule_update,
            merge::merge,
            merge::cherry_pick,
            merge::revert,
            merge::proceed,
            merge::halfway,
            merge::conflict,
            merge::resolve,
            rebase::rebase,
            rebase::rebase_plan,
            rebase::rebase_interactive,
            rebase::squash,
            rebase::absorb,
            rebase::absorb_lines,
            rebase::absorb_targets,
            rebase::prepared_message,
            commit::commit_types,
            commit::check_message,
            commit::commit,
            commit::last_commit,
            commit::draft_available,
            commit::draft_message,
            commit::console_log,
            updates::update_standing,
            updates::update_look,
            updates::update_follow,
            updates::update_daily,
            updates::update_offer,
            updates::update_bring,
            updates::update_install,
            measure::measured,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the furca application");
    measure::mark("built");
    app.run(|_, _| {});
}

#[cfg(test)]
mod tests {
    use super::paths;
    use std::path::{Path, PathBuf};

    #[test]
    fn a_start_opens_its_arguments_but_not_its_flags_or_itself() {
        let cwd = Path::new("work");
        let args = ["furca-desktop", "--verbose", "repo", "other/one"].map(String::from);
        assert_eq!(
            paths(args, cwd),
            [
                PathBuf::from("work").join("repo"),
                PathBuf::from("work").join("other/one")
            ]
        );
        assert!(paths(["furca-desktop".to_owned()], cwd).is_empty());
    }
}
