//! The commands the window calls. Each is async: Tauri runs a plain command
//! on the main thread, which is the thread that draws the window, and no read
//! of a repository - let alone a run of git - may hold that up.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::JoinHandle;

use furca_core::{HeadSummary, Refs, Remote, Repository, Standing, Stash, Submodule, Worktree};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State, Webview};

use crate::maintenance;
use crate::state::{self, Layout, Tab, WindowState, ZoomStep};

/// The window's store and the directory it is saved in.
pub struct Store {
    pub dir: PathBuf,
    pub state: Mutex<WindowState>,
}

impl Store {
    /// Applies `change` to the state, saves it and returns what the window
    /// draws next. A failed save is reported, not hidden: the change stands
    /// on the screen but would not survive a restart.
    pub(crate) fn change<T>(
        &self,
        change: impl FnOnce(&mut WindowState) -> T,
    ) -> Result<(WindowState, T), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "the window's state is poisoned")?;
        let out = change(&mut state);
        state::save(&self.dir, &state)
            .map_err(|e| format!("could not save the window's state: {e}"))?;
        Ok((state.clone(), out))
    }
}

/// The event the window hears when repositories were opened from outside it:
/// furca started again with a path, and handed it to the window already open.
pub const OPENED: &str = "opened";

impl Store {
    /// Opens the repositories at `paths`, each in a tab of its own and the
    /// last one in front, as a drop of several folders does; what does not
    /// open is reported, not thrown.
    pub fn open_paths(&self, app: &AppHandle, paths: &[PathBuf]) -> Result<Opened, String> {
        let mut failed = Vec::new();
        let mut tabs = Vec::new();
        for path in paths {
            match tab_for(path) {
                Ok(tab) => tabs.push(tab),
                Err(reason) => failed.push(Failure {
                    path: path.to_string_lossy().into_owned(),
                    reason,
                }),
            }
        }
        for tab in &tabs {
            maintenance::commit_graph(app, &tab.path);
        }
        let (state, ()) = self.change(|state| {
            for tab in tabs {
                state.open(tab);
            }
        })?;
        Ok(Opened { state, failed })
    }

    /// The same, from another start of furca: the window draws the result.
    pub fn open_from_outside(&self, app: &AppHandle, paths: &[PathBuf]) {
        match self.open_paths(app, paths) {
            Ok(opened) => {
                let _ = app.emit(OPENED, opened);
            }
            Err(reason) => eprintln!("furca: {reason}"),
        }
    }
}

/// A repository that did not open, and why.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Failure {
    pub path: String,
    pub reason: String,
}

/// The state after opening several repositories, with the ones that did not
/// open: a session of eighteen opens the seventeen that are there.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Opened {
    pub state: WindowState,
    pub failed: Vec<Failure>,
}

/// What the left column shows of a repository.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Sidebar {
    pub head: HeadSummary,
    pub refs: Refs,
    pub remotes: Vec<Remote>,
    pub stashes: Vec<Stash>,
    pub submodules: Vec<Submodule>,
    /// The working trees, the main one first; just that one where none is
    /// linked to it.
    pub worktrees: Vec<Worktree>,
}

/// The repositories the owner's record keeps - `furca line`'s list - or why
/// there is none here.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Line {
    Kept { tabs: Vec<Tab> },
    Unavailable { reason: String },
}

/// The tab for the repository that contains `path`: a path inside a working
/// tree opens the repository around it, as `git -C` does.
fn tab_for(path: &Path) -> Result<Tab, String> {
    let repo = Repository::open(path).map_err(|e| e.to_string())?;
    let root = repo.workdir().unwrap_or_else(|| repo.git_dir());
    let root = state::normalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
    Ok(match repo.linked_to() {
        Some(main) => Tab::linked(&root, &main),
        None => Tab::at(&root),
    })
}

/// Runs `work` on a thread of its own and waits for it without holding up
/// the async runtime.
pub(crate) async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("the work stopped: {e}"))?
}

#[tauri::command]
pub async fn window_state(store: State<'_, Store>) -> Result<WindowState, String> {
    store
        .state
        .lock()
        .map(|state| state.clone())
        .map_err(|_| "the window's state is poisoned".to_owned())
}

#[tauri::command]
pub async fn open_tab(
    app: AppHandle,
    store: State<'_, Store>,
    path: String,
) -> Result<WindowState, String> {
    let tab = off_thread(move || tab_for(Path::new(&path))).await?;
    maintenance::commit_graph(&app, &tab.path);
    Ok(store.change(|state| state.open(tab))?.0)
}

/// Opens every one of `tabs` in place of the open tabs, the one at `active`
/// in front: a session, or the line.
async fn open_all(
    app: &AppHandle,
    store: &Store,
    tabs: Vec<Tab>,
    active: Option<usize>,
) -> Result<Opened, String> {
    let wanted = active
        .and_then(|index| tabs.get(index))
        .map(|tab| tab.path.clone());
    let read = off_thread(move || {
        Ok(tabs
            .into_iter()
            .map(|tab| (tab.path.clone(), tab_for(Path::new(&tab.path))))
            .collect::<Vec<_>>())
    })
    .await?;

    let mut open = Vec::new();
    let mut failed = Vec::new();
    let mut front = None;
    for (path, tab) in read {
        match tab {
            Ok(tab) => {
                if wanted.as_deref() == Some(path.as_str()) {
                    front = Some(open.len());
                }
                maintenance::commit_graph(app, &tab.path);
                open.push(tab);
            }
            Err(reason) => failed.push(Failure { path, reason }),
        }
    }
    let (state, ()) = store.change(|state| state.replace(open, front))?;
    Ok(Opened { state, failed })
}

#[tauri::command]
pub async fn close_tab(store: State<'_, Store>, index: usize) -> Result<WindowState, String> {
    Ok(store.change(|state| state.close(index))?.0)
}

#[tauri::command]
pub async fn activate_tab(store: State<'_, Store>, index: usize) -> Result<WindowState, String> {
    Ok(store.change(|state| state.activate(index))?.0)
}

#[tauri::command]
pub async fn move_tab(
    store: State<'_, Store>,
    from: usize,
    to: usize,
) -> Result<WindowState, String> {
    Ok(store.change(|state| state.move_tab(from, to))?.0)
}

#[tauri::command]
pub async fn save_session(store: State<'_, Store>, name: String) -> Result<WindowState, String> {
    let (state, saved) = store.change(|state| state.save_session(&name))?;
    if saved {
        Ok(state)
    } else {
        Err("a session needs a name and at least one open tab".to_owned())
    }
}

#[tauri::command]
pub async fn open_session(
    app: AppHandle,
    store: State<'_, Store>,
    name: String,
) -> Result<Opened, String> {
    let session = store
        .state
        .lock()
        .map_err(|_| "the window's state is poisoned")?
        .session(&name)
        .cloned()
        .ok_or_else(|| format!("there is no session called {name}"))?;
    open_all(&app, &store, session.tabs, session.active).await
}

#[tauri::command]
pub async fn delete_session(store: State<'_, Store>, name: String) -> Result<WindowState, String> {
    Ok(store.change(|state| state.delete_session(&name))?.0)
}

/// Keeps how the person divided a repository's view.
#[tauri::command]
pub async fn set_layout(store: State<'_, Store>, layout: Layout) -> Result<WindowState, String> {
    Ok(store.change(|state| state.layout = layout.held())?.0)
}

/// Draws the window a step larger or smaller, or at the system's size again,
/// and keeps it so.
#[tauri::command]
pub async fn set_zoom(
    webview: Webview,
    store: State<'_, Store>,
    step: ZoomStep,
) -> Result<WindowState, String> {
    let (state, ()) = store.change(|state| state.zoom = state.zoom.stepped(step))?;
    webview
        .set_zoom(state.zoom.factor())
        .map_err(|e| format!("the window did not change its size: {e}"))?;
    Ok(state)
}

/// The line, read from the record as `furca line` reads it.
#[tauri::command]
pub async fn line() -> Result<Line, String> {
    off_thread(|| {
        Ok(match furca_release::Rigger.repositories() {
            Ok(kept) => Line::Kept {
                tabs: kept
                    .iter()
                    .map(|kept| Tab {
                        path: kept.path.to_string_lossy().into_owned(),
                        name: kept.name.clone(),
                    })
                    .collect(),
            },
            Err(reason) => Line::Unavailable { reason },
        })
    })
    .await
}

#[tauri::command]
pub async fn open_line(app: AppHandle, store: State<'_, Store>) -> Result<Opened, String> {
    match line().await? {
        Line::Kept { tabs } => open_all(&app, &store, tabs, Some(0)).await,
        Line::Unavailable { reason } => Err(reason),
    }
}

/// Reads what the left column shows of the repository at `path`.
fn read_sidebar(path: &str) -> Result<Sidebar, String> {
    let repo = Repository::at(path).map_err(|e| e.to_string())?;
    let text = |e: furca_core::Error| e.to_string();
    Ok(Sidebar {
        head: repo.head().map_err(text)?,
        refs: repo.refs().map_err(text)?,
        remotes: repo.remotes().map_err(text)?,
        stashes: repo.stashes().map_err(text)?,
        submodules: repo.submodules().map_err(text)?,
        worktrees: repo.worktrees().map_err(text)?,
    })
}

/// The column of the tab in front, read while the webview starts: the
/// webview takes hundreds of milliseconds to come up, and the read need not
/// wait for it to ask.
#[derive(Default)]
pub struct Early(Mutex<Option<(String, Reading)>>);

/// A read of a column under way on a thread of its own.
type Reading = JoinHandle<Result<Sidebar, String>>;

impl Early {
    /// Starts reading the column of the tab in front of `state`, if any.
    pub fn start(state: &WindowState) -> Self {
        let Some(tab) = state.active.and_then(|index| state.tabs.get(index)) else {
            return Self::default();
        };
        let path = tab.path.clone();
        let reading = std::thread::spawn({
            let path = path.clone();
            move || read_sidebar(&path)
        });
        Self(Mutex::new(Some((path, reading))))
    }

    /// The early read of `path`, once: a later ask reads afresh.
    fn take(&self, path: &str) -> Option<Reading> {
        let mut early = self.0.lock().ok()?;
        match early.take() {
            Some((read, reading)) if read == path => Some(reading),
            other => {
                *early = other;
                None
            }
        }
    }
}

#[tauri::command]
pub async fn sidebar(early: State<'_, Early>, path: String) -> Result<Sidebar, String> {
    let reading = early.take(&path);
    off_thread(move || match reading {
        Some(reading) => reading
            .join()
            .unwrap_or_else(|_| Err("the early read stopped".to_owned())),
        None => read_sidebar(&path),
    })
    .await
}

/// Starts the background work on an open repository - the window asks once
/// it has drawn, so the work never competes with the first frame.
#[tauri::command]
pub async fn maintain(app: AppHandle, path: String) -> Result<(), String> {
    maintenance::commit_graph(&app, &path);
    Ok(())
}

#[tauri::command]
pub async fn standing(path: String) -> Result<Standing, String> {
    off_thread(move || {
        let repo = Repository::at(&path).map_err(|e| e.to_string())?;
        repo.standing().map_err(|e| e.to_string())
    })
    .await
}
