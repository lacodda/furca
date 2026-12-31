//! Who last changed each line of a file, as a commit left it.
//!
//! Read in-process through gitoxide's blame (ADR 0026), the way the rest of
//! the history is read: no `git blame` to start, so the window can blame a
//! file at one commit, then at the commit before a change, as fast as it can
//! be asked to.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use gix::bstr::ByteSlice;
use serde::Serialize;

use crate::Repository;
use crate::diff::{Content, FileChange, FileMode, FileStatus, LineRange, Side};
use crate::error::{Error, Source};
use crate::log::Commit;

/// A file as a commit left it, with the commit that last changed each line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Blame {
    /// The commit the file is read at, as a full hex id.
    pub commit: String,
    /// The file's path there.
    pub path: String,
    /// What the file holds. Only text has lines to blame: a binary or a git
    /// LFS pointer has no hunks and no text.
    pub content: Content,
    /// The text whole, as [`FileDiff`](crate::FileDiff) gives one: bytes
    /// that are not UTF-8 read as U+FFFD, which keeps every line where it
    /// was. `None` when the file is not text.
    pub text: Option<String>,
    /// Runs of lines that one commit last changed, in order: together they
    /// cover every line of the text once.
    pub hunks: Vec<BlameHunk>,
    /// The commits the hunks name, each once, newest first.
    pub commits: Vec<Commit>,
}

/// Lines of the file that one commit last changed, and where they came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BlameHunk {
    /// The lines, counted from 0 in the text of [`Blame::text`].
    pub lines: LineRange,
    /// The commit that last changed them, as a full hex id: one of
    /// [`Blame::commits`].
    pub commit: String,
    /// The file's path in that commit - another one when the file was moved
    /// since.
    pub path: String,
    /// The line, counted from 0, where these lines start in the file as that
    /// commit left it.
    pub origin: u32,
    /// The file's path in the commit's first parent - the one it was moved
    /// from, when the commit moved it - which is what the file is blamed by
    /// before the change, as `previous` in `git blame --porcelain`. `None`
    /// when the commit added the file: there is nothing before it.
    pub previous: Option<String>,
}

impl Repository {
    /// The file at `path` as the commit `revision` names left it, with the
    /// commit that last changed each of its lines - what `git blame` says.
    ///
    /// `revision` is anything git understands; `abc123^` blames the file as
    /// it was before the change `abc123` made. The file is followed through
    /// its renames, under the repository's `diff.renames`. `None` when the
    /// commit has no file at `path`: nothing there, a directory, or a
    /// submodule.
    pub fn blame(&self, revision: &str, path: &str) -> Result<Option<Blame>, Error> {
        let id = self.resolve(revision)?;
        let failed = |source: Source| Error::Blame {
            path: path.to_owned(),
            source,
        };
        let Some((blob, mode)) = self.entry_at(id, path)? else {
            return Ok(None);
        };
        if mode == FileMode::Submodule {
            return Ok(None);
        }
        // What the file holds, judged as a change judges a side: the
        // attributes, git LFS and the size threshold all have a say.
        let mut cache = self
            .inner
            .diff_resource_cache_for_tree_diff()
            .map_err(|e| failed(e.into()))?;
        let added = FileChange {
            path: path.to_owned(),
            status: FileStatus::Added,
            from: None,
            similarity: None,
            before: None,
            after: Some(Side {
                id: Some(blob.to_string()),
                mode,
                content: Content::Unread,
                size: None,
            }),
            lines: None,
        };
        let content = self
            .compare(&mut cache, &added)?
            .after
            .map_or(Content::Binary, |side| side.content);
        let blamed = id.to_string();
        if !matches!(content, Content::Text { .. }) {
            return Ok(Some(Blame {
                commit: blamed,
                path: path.to_owned(),
                content,
                text: None,
                hunks: Vec::new(),
                commits: Vec::new(),
            }));
        }

        let rewrites = self.rewrites().map_err(failed)?;
        let edge = self.inner.shallow_commits().map_err(|e| failed(e.into()))?;
        let outcome = match edge {
            None => {
                let options = gix::repository::blame_file::Options {
                    rewrites,
                    ..Default::default()
                };
                self.inner
                    .blame_file(path.as_bytes().as_bstr(), id, options)
                    .map_err(|e| failed(e.into()))?
            }
            // gitoxide's blame asks for every parent a commit names, and a
            // shallow clone lacks those past its edge.
            Some(edge) => {
                let objects = Cut {
                    objects: &self.inner.objects,
                    edge: edge.iter().copied().collect(),
                };
                let options = gix::blame::Options {
                    diff_algorithm: self.inner.diff_algorithm().map_err(|e| failed(e.into()))?,
                    ranges: Default::default(),
                    since: None,
                    rewrites,
                    debug_track_path: false,
                };
                gix::blame::file(
                    &objects,
                    gix::blame::Start::Commit(id),
                    None,
                    &mut cache,
                    path.as_bytes().as_bstr(),
                    options,
                )
                .map_err(|e| failed(e.into()))?
            }
        };

        let mut commits: HashMap<gix::ObjectId, Commit> = HashMap::new();
        // Where the file was before each commit, asked once per commit and
        // path however many runs it has.
        let mut befores: HashMap<(gix::ObjectId, String), Option<String>> = HashMap::new();
        let mut hunks = Vec::with_capacity(outcome.entries.len());
        for entry in &outcome.entries {
            if let Entry::Vacant(vacant) = commits.entry(entry.commit_id) {
                vacant.insert(self.read_commit(entry.commit_id)?);
            }
            let source = entry
                .source_file_name
                .as_ref()
                .map_or_else(|| path.to_owned(), ToString::to_string);
            let previous = match befores.entry((entry.commit_id, source.clone())) {
                Entry::Occupied(known) => known.get().clone(),
                Entry::Vacant(vacant) => vacant
                    .insert(self.path_before(entry.commit_id, &source)?)
                    .clone(),
            };
            hunks.push(BlameHunk {
                lines: LineRange {
                    start: entry.start_in_blamed_file,
                    count: entry.len.get(),
                },
                commit: entry.commit_id.to_string(),
                path: source,
                origin: entry.start_in_source_file,
                previous,
            });
        }
        // gix hands the hunks over in order; a blame that skipped or
        // repeated a line would draw every line after it against the wrong
        // commit, so it is refused rather than shown.
        let mut next = 0;
        for hunk in &hunks {
            if hunk.lines.start != next {
                return Err(failed(
                    format!("the blame of line {} is missing", next + 1).into(),
                ));
            }
            next += hunk.lines.count;
        }
        let lines = line_count(&outcome.blob);
        if next != lines {
            return Err(failed(
                format!("{next} of the file's {lines} lines were blamed").into(),
            ));
        }
        let mut commits: Vec<Commit> = commits.into_values().collect();
        commits.sort_by(|a, b| {
            b.committer
                .seconds
                .cmp(&a.committer.seconds)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(Some(Blame {
            commit: blamed,
            path: path.to_owned(),
            content,
            text: Some(String::from_utf8_lossy(&outcome.blob).into_owned()),
            hunks,
            commits,
        }))
    }

    /// The path the file at `path` in `commit` had in its first parent: the
    /// same one, the one `commit` moved it from, or none when `commit` added
    /// it or has no parent.
    fn path_before(&self, commit: gix::ObjectId, path: &str) -> Result<Option<String>, Error> {
        let Some(parent) = self.first_parent(commit)? else {
            return Ok(None);
        };
        if self.entry_at(parent, path)?.is_some() {
            return Ok(Some(path.to_owned()));
        }
        self.renamed_from(parent, commit, path)
    }
}

/// The objects of a shallow clone as git reads them: the commits at its edge
/// have no parents, whatever they name.
struct Cut<'a> {
    objects: &'a gix::OdbHandle,
    edge: HashSet<gix::ObjectId>,
}

impl gix::objs::Find for Cut<'_> {
    fn try_find<'a>(
        &self,
        id: &gix::oid,
        buffer: &'a mut Vec<u8>,
    ) -> gix::error::Result<Option<gix::objs::Data<'a>>> {
        if !self.edge.contains(id) {
            return self.objects.try_find(id, buffer);
        }
        let mut whole = Vec::new();
        let Some(commit) = self.objects.try_find(id, &mut whole)? else {
            return Ok(None);
        };
        buffer.clear();
        // The headers end at the first empty line; a line of the message may
        // begin with the same word.
        let mut headers = true;
        for line in commit.data.lines_with_terminator() {
            headers &= line != b"\n";
            if !(headers && line.starts_with(b"parent ")) {
                buffer.extend_from_slice(line);
            }
        }
        Ok(Some(gix::objs::Data {
            data: buffer,
            ..commit
        }))
    }
}

impl gix::objs::FindHeader for Cut<'_> {
    fn try_header(&self, id: &gix::oid) -> gix::error::Result<Option<gix::objs::Header>> {
        self.objects.try_header(id)
    }
}

/// How many lines a text has as a blame counts them: a line is ended by
/// `\n`, and what follows the last one is a line when there is anything.
fn line_count(text: &[u8]) -> u32 {
    let ended = text.iter().filter(|&&byte| byte == b'\n').count();
    let open = usize::from(!text.is_empty() && !text.ends_with(b"\n"));
    u32::try_from(ended + open).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::line_count;

    #[test]
    fn a_line_is_ended_by_a_newline_and_a_tail_is_a_line_too() {
        assert_eq!(line_count(b""), 0);
        assert_eq!(line_count(b"one"), 1);
        assert_eq!(line_count(b"one\n"), 1);
        assert_eq!(line_count(b"one\r\ntwo"), 2);
        assert_eq!(line_count(b"\n\n"), 2);
    }
}
