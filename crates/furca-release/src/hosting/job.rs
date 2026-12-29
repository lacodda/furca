//! The jobs of a run that ended badly: which of them, at which step, and the
//! lines of the log that say why - and whether the run failed at all, or only
//! waited for a machine nobody had.
//!
//! GitHub drops a job it finds no machine for within a quarter of an hour. The
//! run then reads as cancelled, or as failed when a job of its own sums the
//! others up, and nothing in it says a word about the commit. The one mark of
//! it is a note GitHub leaves on the job ([`NO_MACHINE`]).

use serde::Serialize;

use super::{Forge, Run, State};
use crate::patience::Unanswered;

/// What GitHub writes on a job it had no machine for.
pub(super) const NO_MACHINE: &str = "not acquired by Runner";

/// The most lines of a log shown for one job, and of these the ones kept for
/// its end when it says more: a test run sums itself up there.
const LINES: usize = 40;
const LAST_LINES: usize = 12;
/// The lines shown of a log none of whose lines looks like a reason.
const TAIL: usize = 20;
/// The lines shown after one that begins a reason: a panic says where in the
/// first line and what in the second.
const AFTER: usize = 3;
const WIDTH: usize = 200;
/// The most jobs of one run whose logs are read: a matrix that fails does so
/// for one reason in every place.
const LOGS: usize = 4;

/// A job of a run that did not end well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Job {
    pub id: u64,
    pub name: String,
    /// `failure`, `cancelled`, or `dropped` for want of a machine.
    pub state: State,
    /// The step it failed at.
    pub step: Option<String>,
    pub url: String,
    /// What its log says of the failure; empty until it is asked for.
    pub log: Vec<String>,
    /// When the job was queued and when it ended, as the forge writes them.
    #[serde(skip)]
    pub queued: String,
    #[serde(skip)]
    pub ended: String,
}

impl Job {
    /// How it ended and at which step, in a line.
    pub fn said(&self) -> String {
        match (self.state, &self.step) {
            (State::Dropped, _) => format!("`{}` had no machine", self.name),
            (state, Some(step)) => format!("`{}` {} at `{step}`", self.name, state.word()),
            (state, None) => format!("`{}` {}", self.name, state.word()),
        }
    }
}

/// Whether a run whose jobs `bad` ended badly only lacked machines: one of
/// them at least was dropped, and every other was cancelled with it or began
/// after it was gone, as the job does that waits for the rest and sums them
/// up. A job that failed beside a dropped one failed on its own.
pub fn lacked_machines(bad: &[Job]) -> bool {
    let Some(gone) = bad
        .iter()
        .filter(|job| job.state == State::Dropped)
        .map(|job| job.ended.as_str())
        .min()
    else {
        return false;
    };
    bad.iter().all(|job| match job.state {
        State::Failure => job.queued.as_str() >= gone,
        _ => true,
    })
}

/// The jobs of `run` that ended badly, the first few that failed with the lines
/// of their logs that say why. A log that cannot be read is said in its place:
/// the job and the step are known all the same.
pub fn failures(forge: &dyn Forge, run: &Run) -> Result<Vec<Job>, Unanswered> {
    let mut jobs = forge.bad_jobs(run)?;
    if lacked_machines(&jobs) {
        return Ok(jobs);
    }
    let failed = jobs.iter_mut().filter(|job| job.state == State::Failure);
    for job in failed.take(LOGS) {
        job.log = match forge.log(job) {
            Ok(log) => excerpt(&log),
            Err(error) => vec![format!("its log could not be read: {error}")],
        };
    }
    Ok(jobs)
}

/// The lines of a job's log that say why it failed: of the step that ended it,
/// the ones that look like a reason and what follows each, or its last ones
/// when none does.
pub fn excerpt(log: &str) -> Vec<String> {
    let lines: Vec<String> = log.lines().map(plain).collect();
    let step = failed_step(&lines);
    let said: Vec<&String> = step.iter().filter(|line| !line.trim().is_empty()).collect();

    let mut kept = vec![false; said.len()];
    for (at, line) in said.iter().enumerate() {
        if let Some(after) = tells(line) {
            kept[at] = true;
            for (kept, line) in kept[at + 1..].iter_mut().zip(&said[at + 1..]).take(after) {
                *kept |= !passed(line);
            }
        }
    }
    let told: Vec<&String> = if kept.contains(&true) {
        said.iter()
            .zip(&kept)
            .filter(|(_, kept)| **kept)
            .map(|(line, _)| *line)
            .collect()
    } else {
        said[said.len().saturating_sub(TAIL)..].to_vec()
    };

    let shown = |line: &&String| -> String {
        let line = line.strip_prefix("##[error]").unwrap_or(line).trim_end();
        match line.char_indices().nth(WIDTH) {
            Some((at, _)) => format!("{}…", &line[..at]),
            None => line.to_owned(),
        }
    };
    if told.len() <= LINES {
        return told.iter().map(shown).collect();
    }
    let first = LINES - LAST_LINES - 1;
    let last = told.len() - LAST_LINES;
    let mut out: Vec<String> = told[..first].iter().map(shown).collect();
    out.push(format!("… {} more lines …", last - first));
    out.extend(told[last..].iter().map(shown));
    out
}

/// The part of a log the failing step wrote: from the last command begun
/// before the mark that ended the job to that mark. What comes after it is the
/// clearing up of the steps before.
fn failed_step(lines: &[String]) -> &[String] {
    let ended = lines
        .iter()
        .position(|line| line.starts_with("##[error]Process completed with exit code"))
        .map(|at| (at, false))
        // An action, not a command: its last word is the mark itself.
        .or_else(|| {
            lines
                .iter()
                .rposition(|line| line.starts_with("##[error]"))
                .map(|at| (at, true))
        });
    let (to, with_mark) = ended.unwrap_or((lines.len(), false));
    let from = lines[..to]
        .iter()
        .rposition(|line| line.starts_with("##[group]Run "))
        .map_or(0, |began| {
            // The group holds the command itself and its environment.
            lines[began..to]
                .iter()
                .position(|line| line.starts_with("##[endgroup]"))
                .map_or(began + 1, |end| began + end + 1)
        });
    &lines[from..to + usize::from(with_mark)]
}

/// How many lines after `line` belong to it, when it says a reason rather than
/// progress; `None` when it does not.
fn tells(line: &str) -> Option<usize> {
    let line = line.trim_start();
    let begins = [
        "error:",
        "error[",
        "Error:",
        "ERROR",
        "FAIL ",
        "FAILED",
        "failures:",
        "fatal:",
    ];
    // A mark of its own on the line, and nothing under it.
    let marks = ["##[error]", "✗", "✖", "×"];
    if begins.iter().any(|word| line.starts_with(word)) || line.contains(" panicked at ") {
        Some(AFTER)
    } else if marks.iter().any(|mark| line.starts_with(mark))
        // Not every line that says failed: `ok. 3 passed; 0 failed` passed.
        || line.contains("test result: FAILED")
        || line.ends_with(" ... FAILED")
        || line.contains(": error TS")
    {
        Some(0)
    } else {
        None
    }
}

/// Whether a line says that something passed, which is never a part of why
/// something else did not.
fn passed(line: &str) -> bool {
    let line = line.trim();
    line.ends_with(" ... ok") || line.starts_with('✓') || line.starts_with('✔')
}

/// A line of a log without the time GitHub puts before it and the colours a
/// program put into it.
fn plain(line: &str) -> String {
    let line = line.trim_start_matches('\u{feff}');
    let line = match line.split_once(' ') {
        Some((stamp, rest)) if is_stamp(stamp) => rest,
        None if is_stamp(line) => "",
        _ => line,
    };
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        // `ESC [ parameters letter`: the letter ends it.
        if chars.next() == Some('[') {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    out
}

/// `2026-10-11T10:05:00.1234567Z`.
fn is_stamp(word: &str) -> bool {
    let bytes = word.as_bytes();
    bytes.len() > 20
        && bytes[4] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes.last() == Some(&b'Z')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(name: &str, state: State, queued: &str, ended: &str) -> Job {
        Job {
            id: 1,
            name: name.to_owned(),
            state,
            step: None,
            url: String::new(),
            log: Vec::new(),
            queued: queued.to_owned(),
            ended: ended.to_owned(),
        }
    }

    #[test]
    fn a_run_lacked_machines_when_nothing_failed_on_its_own() {
        let mac = job("macos", State::Dropped, "10:00", "10:15");
        let sums = job("ci", State::Failure, "10:21", "10:22");
        let beside = job("linux", State::Failure, "10:00", "10:20");
        let with_it = job("windows", State::Cancelled, "10:00", "10:16");

        assert!(lacked_machines(std::slice::from_ref(&mac)));
        assert!(lacked_machines(&[
            mac.clone(),
            sums.clone(),
            with_it.clone()
        ]));
        assert!(
            !lacked_machines(&[mac, beside, sums.clone()]),
            "a job queued beside it failed on its own"
        );
        assert!(!lacked_machines(&[sums]), "nothing was dropped");
        assert!(!lacked_machines(&[with_it]), "somebody cancelled it");
        assert!(!lacked_machines(&[]));
    }

    /// A log as GitHub sends it: a mark at its head, a time before every line,
    /// a program's colours, and the clearing up after the step that failed.
    fn log(step: &[&str]) -> String {
        let head = [
            "##[group]Run cargo fmt --all --check",
            "cargo fmt --all --check",
            "##[endgroup]",
            "error: this belongs to a step that passed",
            "##[group]Run cargo test --workspace",
            "cargo test --workspace",
            "shell: /usr/bin/bash -e {0}",
            "##[endgroup]",
        ];
        let tail = [
            "##[error]Process completed with exit code 101.",
            "Post job cleanup.",
            "error: of no interest",
        ];
        let lines: Vec<String> = head
            .iter()
            .chain(step)
            .chain(&tail)
            .map(|line| format!("2026-10-11T10:05:00.1234567Z {line}"))
            .collect();
        format!("\u{feff}{}\n", lines.join("\n"))
    }

    #[test]
    fn a_log_is_read_for_what_the_failing_step_says() {
        let text = log(&[
            "\u{1b}[32m   Compiling\u{1b}[0m app v0.3.0",
            "test reads ... ok",
            "test writes ... FAILED",
            "test walks ... ok",
            "",
            "failures:",
            "",
            "---- writes stdout ----",
            "thread 'writes' (3603) panicked at tests/it.rs:229:9:",
            "left: 1, right: 2",
            "note: run with `RUST_BACKTRACE=1`",
            "",
            "test result: FAILED. 2 passed; 1 failed; 0 ignored",
        ]);
        assert_eq!(
            excerpt(&text),
            [
                "test writes ... FAILED",
                "failures:",
                "---- writes stdout ----",
                "thread 'writes' (3603) panicked at tests/it.rs:229:9:",
                "left: 1, right: 2",
                "note: run with `RUST_BACKTRACE=1`",
                "test result: FAILED. 2 passed; 1 failed; 0 ignored",
            ]
        );
    }

    #[test]
    fn a_log_with_no_reason_in_it_shows_its_end() {
        let step: Vec<String> = (1..=30).map(|n| format!("Diff in line {n}")).collect();
        let step: Vec<&str> = step.iter().map(String::as_str).collect();
        let shown = excerpt(&log(&step));
        assert_eq!(shown.len(), TAIL);
        assert_eq!(shown[0], "Diff in line 11");
        assert_eq!(shown[TAIL - 1], "Diff in line 30");
    }

    #[test]
    fn a_long_reason_keeps_its_beginning_and_its_end() {
        let step: Vec<String> = (1..=100).map(|n| format!("error: number {n}")).collect();
        let step: Vec<&str> = step.iter().map(String::as_str).collect();
        let shown = excerpt(&log(&step));
        assert_eq!(shown.len(), LINES);
        assert_eq!(shown[0], "error: number 1");
        assert_eq!(shown[LINES - LAST_LINES - 1], "… 61 more lines …");
        assert_eq!(shown[LINES - 1], "error: number 100");
    }

    #[test]
    fn an_action_that_fails_says_so_in_its_mark() {
        let text = "2026-10-11T10:05:00.1234567Z ##[group]Run acme/deploy@v2\n\
                    2026-10-11T10:05:00.1234567Z ##[endgroup]\n\
                    2026-10-11T10:05:01.1234567Z ##[error]No page is set up here\n\
                    2026-10-11T10:05:02.1234567Z Post job cleanup.\n";
        assert_eq!(excerpt(text), ["No page is set up here"]);
        assert_eq!(excerpt(""), Vec::<String>::new());
    }

    #[test]
    fn a_line_too_long_to_read_is_cut_at_a_letter() {
        let long = format!("error: {}", "ж".repeat(400));
        let shown = excerpt(&log(&[&long]));
        assert_eq!(shown[0].chars().count(), WIDTH + 1);
        assert!(shown[0].ends_with("ж…"));
    }
}
