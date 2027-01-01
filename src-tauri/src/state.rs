//! What the window remembers between runs: the open tabs, the repositories
//! opened lately, the sessions saved under a name, and how a repository's
//! view is divided.
//!
//! The store is the one truth about the tabs. The window sends intents -
//! open this, close that, save these as a session - and draws the state each
//! one returns, so the order of the tabs, the recent list and the sessions
//! are decided here, where they are tested, and written to disk after every
//! change, so a crash loses nothing that was on the screen.

use std::path::{Component, Path, PathBuf, Prefix};

use serde::{Deserialize, Serialize};

/// How many repositories the recent list keeps.
pub const RECENT: usize = 12;

/// The file the state lives in, inside the app's data directory.
pub(crate) const FILE: &str = "state.json";

/// Where an unreadable state file is moved aside, rather than overwritten.
const BROKEN: &str = "state.broken.json";

/// Everything the window remembers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
pub struct WindowState {
    /// The open repositories, in the order of their tabs.
    pub tabs: Vec<Tab>,
    /// The tab in front; `None` when no tab is open.
    pub active: Option<usize>,
    /// Repositories opened lately, the most recent first.
    pub recent: Vec<Tab>,
    /// Sets of tabs saved under a name, sorted by name.
    pub sessions: Vec<Session>,
    /// How a repository's view is divided, as the person left it. A state
    /// saved before there was one opens with the first layout.
    #[serde(default)]
    pub layout: Layout,
    /// How large the window is drawn.
    #[serde(default)]
    pub zoom: Zoom,
}

/// How large the window is drawn, in percent of the size the system draws it
/// at. One size for the whole window, kept between runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Zoom(u16);

/// The sizes a step goes through: the ones a browser's keys do.
const ZOOMS: [u16; 11] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200];

/// A step between them, or back to the system's own size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
pub enum ZoomStep {
    In,
    Out,
    Actual,
}

impl Default for Zoom {
    fn default() -> Self {
        Self(100)
    }
}

impl Zoom {
    /// The size after `step`; the last one in either direction stays.
    #[must_use]
    pub fn stepped(self, step: ZoomStep) -> Self {
        let [least, .., most] = ZOOMS;
        match step {
            ZoomStep::In => Self(
                ZOOMS
                    .into_iter()
                    .find(|&size| size > self.0)
                    .unwrap_or(most),
            ),
            ZoomStep::Out => Self(
                ZOOMS
                    .into_iter()
                    .rfind(|&size| size < self.0)
                    .unwrap_or(least),
            ),
            ZoomStep::Actual => Self::default(),
        }
    }

    /// What the webview is told. A size written into the file by hand is held
    /// to the ones a step can reach: a window drawn at a hundredth of its size
    /// has nothing in it to press.
    pub fn factor(self) -> f64 {
        let [least, .., most] = ZOOMS;
        f64::from(self.0.clamp(least, most)) / 100.0
    }
}

/// How a repository's view is divided: one layout for every tab, as Fork
/// keeps it, since the person's screen is the same whichever tab is in
/// front.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
pub struct Layout {
    /// The graph above and the chosen commit's details below, in percent of
    /// the height.
    pub details: Vec<f64>,
    /// The changed files and the diff beside them, in percent of the width.
    pub files: Vec<f64>,
    /// How a file's change is drawn.
    pub diff: DiffLayout,
    /// The view above and the console below, in percent of the height.
    #[serde(default = "console_shares")]
    pub console: Vec<f64>,
    /// Whether the console is open.
    #[serde(default)]
    pub console_open: bool,
    /// Whether the chosen commit's details are shown under the graph.
    #[serde(default = "shown")]
    pub details_open: bool,
}

fn shown() -> bool {
    true
}

fn console_shares() -> Vec<f64> {
    vec![70.0, 30.0]
}

/// How a file's change is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
pub enum DiffLayout {
    /// Before and after in two columns kept level.
    Split,
    /// One column, the removed lines over the added ones.
    Inline,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            details: vec![55.0, 45.0],
            files: vec![30.0, 70.0],
            diff: DiffLayout::Split,
            console: console_shares(),
            console_open: false,
            details_open: shown(),
        }
    }
}

impl Layout {
    /// The layout to keep: a division the window sent that is not two shares
    /// of the whole - a hand-edited file, a window from another version - is
    /// put back to the first one rather than drawn as a pane of no size.
    pub fn held(self) -> Self {
        let first = Self::default();
        let fits = |shares: &[f64]| {
            shares.len() == 2
                && shares
                    .iter()
                    .all(|share| share.is_finite() && *share >= 0.0)
                && (shares.iter().sum::<f64>() - 100.0).abs() < 0.5
        };
        Self {
            details: if fits(&self.details) {
                self.details
            } else {
                first.details
            },
            files: if fits(&self.files) {
                self.files
            } else {
                first.files
            },
            diff: self.diff,
            console: if fits(&self.console) {
                self.console
            } else {
                first.console
            },
            console_open: self.console_open,
            details_open: self.details_open,
        }
    }
}

/// An open repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Tab {
    /// The root of the working tree, or the git directory of a bare
    /// repository: the one path a repository is known by.
    pub path: String,
    /// What the tab says: the root's directory name, after the repository's
    /// for a worktree linked to it.
    pub name: String,
}

/// A set of tabs saved under a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Session {
    pub name: String,
    /// The repositories it opens, in tab order.
    pub tabs: Vec<Tab>,
    /// The tab it puts in front.
    pub active: Option<usize>,
}

impl Tab {
    /// The tab for the repository rooted at `root`.
    pub fn at(root: &Path) -> Self {
        let path = root.to_string_lossy().into_owned();
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone());
        Self { path, name }
    }

    /// The tab for the worktree rooted at `root`, linked to the repository
    /// whose main one is at `main`: a directory called after a branch does
    /// not say of what.
    pub fn linked(root: &Path, main: &Path) -> Self {
        let tab = Self::at(root);
        Self {
            name: format!("{} · {}", Self::at(main).name, tab.name),
            ..tab
        }
    }
}

impl WindowState {
    /// Opens `tab` and puts it in front: the existing tab if the repository
    /// is open already, a new one after the tab in front otherwise. Either
    /// way it goes to the top of the recent list.
    pub fn open(&mut self, tab: Tab) {
        self.remember(&tab);
        if let Some(index) = self.tabs.iter().position(|open| open.path == tab.path) {
            self.active = Some(index);
            return;
        }
        let at = self.active.map_or(self.tabs.len(), |active| active + 1);
        self.tabs.insert(at, tab);
        self.active = Some(at);
    }

    /// Replaces the open tabs with `tabs`, the one at `active` in front;
    /// what a session does when it opens. A repository listed twice is
    /// opened once.
    pub fn replace(&mut self, tabs: Vec<Tab>, active: Option<usize>) {
        let wanted = active
            .and_then(|index| tabs.get(index))
            .map(|tab| tab.path.clone());
        self.tabs.clear();
        for tab in tabs {
            if !self.tabs.iter().any(|open| open.path == tab.path) {
                self.tabs.push(tab);
            }
        }
        self.active = match wanted {
            Some(path) => self.tabs.iter().position(|tab| tab.path == path),
            None => None,
        }
        .or(if self.tabs.is_empty() { None } else { Some(0) });
    }

    /// Closes the tab at `index`. The tab to its right comes to the front,
    /// or the one to its left when it was the last - the way every tabbed
    /// window behaves. An index past the end changes nothing.
    pub fn close(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        self.active = match self.active {
            _ if self.tabs.is_empty() => None,
            Some(active) if active > index => Some(active - 1),
            Some(active) if active == index => Some(index.min(self.tabs.len() - 1)),
            other => other,
        };
    }

    /// Closes the tab of the repository at `path` and takes it off the recent
    /// list: its directory is gone, and neither would open anything.
    pub fn forget(&mut self, path: &str) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.path == path) {
            self.close(index);
        }
        self.recent.retain(|recent| recent.path != path);
    }

    /// Puts the tab at `index` in front.
    pub fn activate(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = Some(index);
        }
    }

    /// Moves the tab at `from` to `to`, keeping the same tab in front.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }
        let front = self.active.map(|active| self.tabs[active].path.clone());
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = front.and_then(|path| self.tabs.iter().position(|tab| tab.path == path));
    }

    /// Saves the open tabs as the session `name`, replacing one of the same
    /// name. A name is trimmed; an empty one, or no tabs, saves nothing.
    pub fn save_session(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.tabs.is_empty() {
            return false;
        }
        let session = Session {
            name: name.to_owned(),
            tabs: self.tabs.clone(),
            active: self.active,
        };
        match self.sessions.iter_mut().find(|saved| saved.name == name) {
            Some(saved) => *saved = session,
            None => self.sessions.push(session),
        }
        self.sessions
            .sort_by_key(|session| session.name.to_lowercase());
        true
    }

    /// Forgets the session `name`.
    pub fn delete_session(&mut self, name: &str) {
        self.sessions.retain(|session| session.name != name);
    }

    /// The session `name`, if one is saved.
    pub fn session(&self, name: &str) -> Option<&Session> {
        self.sessions.iter().find(|session| session.name == name)
    }

    fn remember(&mut self, tab: &Tab) {
        self.recent.retain(|recent| recent.path != tab.path);
        self.recent.insert(0, tab.clone());
        self.recent.truncate(RECENT);
    }
}

/// The state in `dir`, or a fresh one when there is none yet.
///
/// A file that cannot be read is moved aside as `state.broken.json` and the
/// window starts empty: losing a list of tabs is better than a window that
/// does not open, and the file is still there to be looked at.
pub fn load(dir: &Path) -> WindowState {
    let path = dir.join(FILE);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return WindowState::default();
    };
    match serde_json::from_str(&text) {
        Ok(state) => state,
        Err(error) => {
            eprintln!(
                "furca: {} is unreadable ({error}); starting empty",
                path.display()
            );
            let _ = std::fs::rename(&path, dir.join(BROKEN));
            WindowState::default()
        }
    }
}

/// Writes `state` into `dir`: to a file beside it first, then renamed over
/// the old one, so a crash in the middle leaves the old state, not half of
/// the new one.
pub fn save(dir: &Path, state: &WindowState) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let text = serde_json::to_string_pretty(state).map_err(std::io::Error::other)?;
    let next = dir.join("state.json.next");
    std::fs::write(&next, text)?;
    std::fs::rename(&next, dir.join(FILE))
}

/// A repository root as the store knows it: absolute, with every link and
/// `..` resolved and the letters of each component as the disk has them, so
/// one repository reached two ways is one tab, not two.
///
/// `canonicalize` on Windows answers in the `\\?\C:\...` form, which no
/// person writes and some tools refuse; a plain drive path is given back
/// without it. A network path keeps the form it needs.
pub fn normalize(path: &Path) -> std::io::Result<PathBuf> {
    let canonical = std::fs::canonicalize(path)?;
    let mut components = canonical.components();
    if let Some(Component::Prefix(prefix)) = components.next()
        && let Prefix::VerbatimDisk(letter) = prefix.kind()
    {
        let mut plain = PathBuf::from(format!("{}:\\", char::from(letter)));
        for component in components {
            if !matches!(component, Component::RootDir) {
                plain.push(component.as_os_str());
            }
        }
        return Ok(plain);
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(name: &str) -> Tab {
        Tab {
            path: format!("/repos/{name}"),
            name: name.to_owned(),
        }
    }

    fn names(state: &WindowState) -> Vec<&str> {
        state.tabs.iter().map(|tab| tab.name.as_str()).collect()
    }

    #[test]
    fn a_new_tab_opens_after_the_one_in_front_and_comes_to_the_front() {
        let mut state = WindowState::default();
        state.open(tab("a"));
        state.open(tab("b"));
        state.activate(0);
        state.open(tab("c"));
        assert_eq!(names(&state), ["a", "c", "b"]);
        assert_eq!(state.active, Some(1));
    }

    #[test]
    fn opening_an_open_repository_brings_its_tab_forward() {
        let mut state = WindowState::default();
        state.open(tab("a"));
        state.open(tab("b"));
        state.open(tab("a"));
        assert_eq!(names(&state), ["a", "b"]);
        assert_eq!(state.active, Some(0));
    }

    #[test]
    fn closing_the_tab_in_front_brings_its_right_neighbour_forward() {
        let mut state = WindowState::default();
        for name in ["a", "b", "c"] {
            state.open(tab(name));
        }
        state.activate(1);
        state.close(1);
        assert_eq!(names(&state), ["a", "c"]);
        assert_eq!(state.active, Some(1), "c, which was right of b");

        state.close(1);
        assert_eq!(state.active, Some(0), "the last tab closed: its left one");
        state.close(0);
        assert_eq!(state.active, None);
    }

    #[test]
    fn a_repository_that_is_gone_leaves_the_tabs_and_the_recent_list() {
        let mut state = WindowState::default();
        for name in ["a", "b"] {
            state.open(tab(name));
        }
        let gone = tab("a").path;
        state.forget(&gone);
        assert_eq!(names(&state), ["b"]);
        assert_eq!(state.active, Some(0), "the one in front stays there");
        assert!(state.recent.iter().all(|recent| recent.path != gone));
        // Not open and not recent: nothing to take away.
        state.forget(&gone);
        assert_eq!(names(&state), ["b"]);
    }

    #[test]
    fn a_worktrees_tab_says_whose_it_is() {
        let root = Path::new("src").join("app.worktrees").join("fix-footer");
        let tab = Tab::linked(&root, &Path::new("src").join("app"));
        assert_eq!(tab.name, "app · fix-footer");
        assert_eq!(tab.path, root.to_string_lossy());
    }

    #[test]
    fn closing_a_tab_left_of_the_front_keeps_the_same_tab_in_front() {
        let mut state = WindowState::default();
        for name in ["a", "b", "c"] {
            state.open(tab(name));
        }
        state.close(0);
        assert_eq!(state.active.map(|i| state.tabs[i].name.as_str()), Some("c"));
    }

    #[test]
    fn moving_a_tab_keeps_the_same_tab_in_front() {
        let mut state = WindowState::default();
        for name in ["a", "b", "c"] {
            state.open(tab(name));
        }
        state.activate(0);
        state.move_tab(0, 2);
        assert_eq!(names(&state), ["b", "c", "a"]);
        assert_eq!(state.active, Some(2));
        state.move_tab(5, 0);
        assert_eq!(
            names(&state),
            ["b", "c", "a"],
            "an index past the end moves nothing"
        );

        // A tab moved past the one in front shifts it, and it stays in front.
        state.activate(0);
        state.move_tab(1, 2);
        assert_eq!(names(&state), ["b", "a", "c"]);
        assert_eq!(state.active, Some(0), "b, which did not move");
        state.move_tab(2, 0);
        assert_eq!(names(&state), ["c", "b", "a"]);
        assert_eq!(state.active, Some(1), "b, pushed right by c");
    }

    #[test]
    fn the_recent_list_is_most_recent_first_without_repeats_and_capped() {
        let mut state = WindowState::default();
        for index in 0..RECENT + 3 {
            state.open(tab(&format!("r{index}")));
        }
        state.open(tab("r5"));
        assert_eq!(state.recent.len(), RECENT);
        assert_eq!(state.recent[0].name, "r5");
        assert_eq!(state.recent.iter().filter(|t| t.name == "r5").count(), 1);
    }

    #[test]
    fn a_session_restores_its_tabs_and_the_one_in_front() {
        let mut state = WindowState::default();
        for name in ["a", "b", "c"] {
            state.open(tab(name));
        }
        state.activate(1);
        assert!(state.save_session("  work "));
        state.replace(vec![tab("x")], Some(0));

        let session = state.session("work").expect("saved, trimmed").clone();
        state.replace(session.tabs, session.active);
        assert_eq!(names(&state), ["a", "b", "c"]);
        assert_eq!(state.active, Some(1));
    }

    #[test]
    fn saving_under_a_name_again_replaces_and_nothing_saves_nothing() {
        let mut state = WindowState::default();
        assert!(!state.save_session("empty"), "no tabs, no session");
        state.open(tab("a"));
        assert!(state.save_session("s"));
        state.open(tab("b"));
        assert!(state.save_session("s"));
        assert_eq!(state.sessions.len(), 1);
        assert_eq!(state.sessions[0].tabs.len(), 2);
        assert!(!state.save_session("   "));
        state.delete_session("s");
        assert!(state.sessions.is_empty());
    }

    #[test]
    fn replacing_drops_a_repeated_repository_and_keeps_the_wanted_front() {
        let mut state = WindowState::default();
        state.replace(vec![tab("a"), tab("b"), tab("a"), tab("c")], Some(3));
        assert_eq!(names(&state), ["a", "b", "c"]);
        assert_eq!(state.active, Some(2), "c, wherever it ends up");
    }

    #[test]
    fn the_state_survives_a_save_and_a_load() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut state = WindowState::default();
        state.open(tab("a"));
        state.save_session("one");
        save(dir.path(), &state).expect("saved");
        assert_eq!(load(dir.path()), state);
    }

    #[test]
    fn an_unreadable_file_is_moved_aside_and_the_window_starts_empty() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join(FILE), "{ not json").expect("written");
        assert_eq!(load(dir.path()), WindowState::default());
        assert!(dir.path().join(BROKEN).is_file());
    }

    #[test]
    fn one_repository_reached_two_ways_is_one_path() {
        let dir = tempfile::tempdir().expect("temp dir");
        let inner = dir.path().join("repo");
        std::fs::create_dir(&inner).expect("dir");
        let around = inner.join("..").join("repo");
        assert_eq!(normalize(&inner).unwrap(), normalize(&around).unwrap());
        let text = normalize(&inner).unwrap().to_string_lossy().into_owned();
        assert!(!text.starts_with(r"\\?\"), "{text}");
    }

    #[test]
    fn a_state_saved_before_the_layout_opens_with_the_first_one() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tabs =
            r#"{"tabs":[{"path":"/repos/a","name":"a"}],"active":0,"recent":[],"sessions":[]}"#;
        std::fs::write(dir.path().join(FILE), tabs).expect("written");
        let state = load(dir.path());
        assert_eq!(names(&state), ["a"], "the tabs are kept");
        assert_eq!(state.layout, Layout::default());
        assert_eq!(state.zoom, Zoom::default());
    }

    #[test]
    fn a_layout_saved_before_the_details_could_be_closed_shows_them() {
        let dir = tempfile::tempdir().expect("temp dir");
        let saved = r#"{"tabs":[],"active":null,"recent":[],"sessions":[],
            "layout":{"details":[60,40],"files":[30,70],"diff":"inline","console_open":true}}"#;
        std::fs::write(dir.path().join(FILE), saved).expect("written");
        let layout = load(dir.path()).layout;
        assert!(layout.details_open);
        assert_eq!(layout.diff, DiffLayout::Inline, "the rest of it is kept");
    }

    #[test]
    fn the_window_is_drawn_a_step_larger_or_smaller_and_kept_so() {
        let walk = |from: Zoom, step: ZoomStep| {
            std::iter::successors(Some(from), |zoom| {
                let next = zoom.stepped(step);
                (next != *zoom).then_some(next)
            })
            .map(|zoom| zoom.0)
            .collect::<Vec<_>>()
        };
        let first = Zoom::default();
        assert_eq!(walk(first, ZoomStep::In), [100, 110, 125, 150, 175, 200]);
        assert_eq!(walk(first, ZoomStep::Out), [100, 90, 80, 75, 67, 50]);
        assert_eq!(Zoom(175).stepped(ZoomStep::Actual), first);
        assert!((first.factor() - 1.0).abs() < f64::EPSILON);

        let dir = tempfile::tempdir().expect("temp dir");
        let state = WindowState {
            zoom: Zoom(125),
            ..WindowState::default()
        };
        save(dir.path(), &state).expect("saved");
        assert_eq!(load(dir.path()).zoom, Zoom(125));
    }

    #[test]
    fn a_size_written_by_hand_still_draws_a_window() {
        for (written, drawn) in [(0, 0.5), (1, 0.5), (105, 1.05), (900, 2.0)] {
            let factor = Zoom(written).factor();
            assert!((factor - drawn).abs() < f64::EPSILON, "{written}: {factor}");
        }
        assert_eq!(Zoom(105).stepped(ZoomStep::In), Zoom(110));
        assert_eq!(Zoom(900).stepped(ZoomStep::Out), Zoom(200));
        assert_eq!(Zoom(0).stepped(ZoomStep::Out), Zoom(50));
    }

    #[test]
    fn a_layout_that_is_not_two_shares_of_the_whole_is_put_back() {
        let kept = Layout {
            details: vec![70.0, 30.0],
            files: vec![25.5, 74.5],
            diff: DiffLayout::Inline,
            console: vec![60.0, 40.0],
            console_open: true,
            details_open: false,
        };
        assert_eq!(kept.clone().held(), kept);

        let first = Layout::default();
        for broken in [
            vec![],
            vec![100.0],
            vec![60.0, 60.0],
            vec![f64::NAN, 50.0],
            vec![-10.0, 110.0],
        ] {
            let held = Layout {
                details: broken.clone(),
                files: broken.clone(),
                diff: DiffLayout::Inline,
                console: broken.clone(),
                console_open: true,
                details_open: false,
            }
            .held();
            assert_eq!(held.details, first.details, "{broken:?}");
            assert_eq!(held.files, first.files, "{broken:?}");
            assert_eq!(held.console, first.console, "{broken:?}");
            assert_eq!(held.diff, DiffLayout::Inline, "the rest of it stands");
            assert!(held.console_open, "the rest of it stands");
            assert!(!held.details_open, "the rest of it stands");
        }
    }
}
