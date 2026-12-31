//! A commit's details and one file's change, for the pane under the graph;
//! one file's history and its blame, for the file's own view.
//!
//! Each is read on a thread of its own: a commit of a few thousand files
//! reads every blob it touched to count their lines, a long file's diff is a
//! read of both sides, and a blame walks the history back to every line's
//! first commit - none of them may hold up the window.

use furca_core::{Blame, Details, FileChange, FileDiff, FileLog, Repository};

use crate::commands::off_thread;
use crate::measure;

/// The commit `id` of the repository at `path`: who made it, the whole
/// message and the files it changed against its first parent.
#[tauri::command]
pub async fn details(path: String, id: String) -> Result<Details, String> {
    off_thread(move || {
        Repository::at(&path)
            .and_then(|repo| repo.details(&id))
            .map_err(|e| e.to_string())
    })
    .await
}

/// One file's change, as `details` or `file_log` listed it: both texts and
/// the hunks between them.
#[tauri::command]
pub async fn file_diff(path: String, file: FileChange) -> Result<FileDiff, String> {
    off_thread(move || {
        measure::mark("diff-command");
        let read = Repository::at(&path)
            .and_then(|repo| repo.diff(&file))
            .map_err(|e| e.to_string());
        measure::mark("diff-answered");
        read
    })
    .await
}

/// The commits that changed `file`, from `revision` down its first parents,
/// newest first and at most `limit`, each with what it did to the file.
#[tauri::command]
pub async fn file_log(
    path: String,
    revision: String,
    file: String,
    limit: usize,
) -> Result<FileLog, String> {
    off_thread(move || {
        Repository::at(&path)
            .and_then(|repo| repo.file_log(&revision, &file, limit))
            .map_err(|e| e.to_string())
    })
    .await
}

/// `file` as `revision` left it, with the commit that last changed each
/// line; `None` when there is no file there.
#[tauri::command]
pub async fn blame(path: String, revision: String, file: String) -> Result<Option<Blame>, String> {
    off_thread(move || {
        Repository::at(&path)
            .and_then(|repo| repo.blame(&revision, &file))
            .map_err(|e| e.to_string())
    })
    .await
}

/// The paths git tracks, as the index has them: what the palette offers when
/// it asks which file's history to show.
#[tauri::command]
pub async fn tracked_files(path: String) -> Result<Vec<String>, String> {
    off_thread(move || {
        Repository::at(&path)
            .and_then(|repo| repo.tracked_paths())
            .map_err(|e| e.to_string())
    })
    .await
}
