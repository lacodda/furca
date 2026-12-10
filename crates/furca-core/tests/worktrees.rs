//! Worktrees and submodules against throwaway repositories: a working
//! repository called `app`, the bare `origin` it follows, and a library it can
//! take as a submodule - all in a temp directory.

use std::path::{Path, PathBuf};
use std::process::Command;

use furca_core::{Checkout, Error, Progress, Repository, Worktree, WorktreeLosses};

struct Place {
    dir: tempfile::TempDir,
}

impl Place {
    fn new() -> Place {
        let place = Place {
            dir: tempfile::tempdir().expect("temp dir"),
        };
        let root = place.root();
        std::fs::create_dir_all(root.join("no-hooks")).expect("hooks dir");
        git(
            &root,
            &[
                "init",
                "--quiet",
                "--bare",
                "--initial-branch=main",
                "origin.git",
            ],
        );
        git(&root, &["init", "--quiet", "--initial-branch=main", "app"]);
        configure(&place.app(), &root.join("no-hooks"));
        let app = place.app();
        git(&app, &["remote", "add", "origin", "../origin.git"]);
        commit(&app, "README.md");
        git(
            &app,
            &["push", "--quiet", "--set-upstream", "origin", "main"],
        );
        place
    }

    /// The temp directory as the file system names it: its short name, or a
    /// link to it, would be another path than the one a worktree is given.
    fn root(&self) -> PathBuf {
        let real = std::fs::canonicalize(self.dir.path()).expect("real path");
        let text = real.to_string_lossy();
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
    }

    fn app(&self) -> PathBuf {
        self.root().join("app")
    }

    fn open(&self) -> Repository {
        Repository::open(self.app()).expect("furca-core opens the repository")
    }

    /// A worktree of `app` on the new branch `branch`, where furca puts it.
    fn linked(&self, branch: &str) -> Worktree {
        self.open()
            .git()
            .start(branch, None, None)
            .expect("starts")
            .worktree
    }

    /// `app` with the library `lib` as the submodule `libs/core`, and the
    /// commit it records.
    fn with_a_submodule(&self) -> String {
        let root = self.root();
        git(&root, &["init", "--quiet", "--initial-branch=main", "lib"]);
        configure(&root.join("lib"), &root.join("no-hooks"));
        let pinned = commit(&root.join("lib"), "lib.txt");
        let lib = text(&root.join("lib")).replace('\\', "/");
        git(
            &self.app(),
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "--quiet",
                &lib,
                "libs/core",
            ],
        );
        configure(&self.app().join("libs/core"), &root.join("no-hooks"));
        git(&self.app(), &["commit", "--quiet", "-m", "feat: take lib"]);
        pinned
    }
}

/// A commit of `file` in the repository at `dir`, on whatever `HEAD` is on.
fn commit(dir: &Path, file: &str) -> String {
    std::fs::write(dir.join(file), format!("{file}\n")).expect("write");
    git(dir, &["add", "--all"]);
    git(
        dir,
        &["commit", "--quiet", "-m", &format!("feat: add {file}")],
    );
    git(dir, &["rev-parse", "HEAD"])
}

/// A repository's own configuration that shuts out the machine's.
fn configure(dir: &Path, hooks: &Path) {
    for (key, value) in [
        ("user.name", "Ada Author"),
        ("user.email", "ada@example.com"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
        ("core.hooksPath", hooks.to_str().expect("utf-8 path")),
    ] {
        git(dir, &["config", key, value]);
    }
}

/// The test's own `git`, with the machine's configuration shut out.
fn git(dir: &Path, args: &[&str]) -> String {
    let empty = std::env::temp_dir().join("furca-core-tests.gitconfig");
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", &empty)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("utf-8")
        .trim()
        .to_owned()
}

fn text(path: &Path) -> String {
    path.to_str().expect("utf-8 path").to_owned()
}

#[test]
fn work_starts_on_a_new_branch_in_a_directory_beside_the_repository() {
    let place = Place::new();
    let app = place.app();
    let started = place
        .open()
        .git()
        .start("feature/login", None, None)
        .expect("starts");
    assert!(started.made);
    assert_eq!(started.from.as_deref(), Some("main"));
    let at = place.root().join("app.worktrees").join("feature-login");
    assert_eq!(started.worktree.path, text(&at));
    assert!(at.join("README.md").exists(), "checked out");
    assert_eq!(
        git(&at, &["branch", "--show-current"]),
        "feature/login",
        "git says the same"
    );

    // The same list from either side of the link.
    let seen_from = |dir: &Path| {
        Repository::at(dir)
            .expect("opens")
            .worktrees()
            .expect("a list")
    };
    let from_main = seen_from(&app);
    let from_linked = seen_from(&at);
    let in_short = |list: &[Worktree]| -> Vec<(String, Option<String>, bool, bool)> {
        list.iter()
            .map(|tree| {
                (
                    tree.path.clone(),
                    tree.branch.clone(),
                    tree.main,
                    tree.current,
                )
            })
            .collect()
    };
    let main = |current| (text(&app), Some("main".to_owned()), true, current);
    let linked = |current| (text(&at), Some("feature/login".to_owned()), false, current);
    assert_eq!(in_short(&from_main), [main(true), linked(false)]);
    assert_eq!(in_short(&from_linked), [main(false), linked(true)]);
    assert_eq!(from_main[1].commit, from_main[0].commit);
    assert_eq!(place.open().linked_to(), None);
    assert_eq!(Repository::at(&at).expect("opens").linked_to(), Some(app));

    // Started again, from the other side: nothing is made, and the answer is
    // where it is.
    let again = Repository::at(&at)
        .expect("opens")
        .git()
        .start("feature/login", None, None)
        .expect("starts");
    assert!(!again.made);
    assert_eq!(again.worktree.path, text(&at));

    // A worktree made from a linked one goes beside the main one too.
    let next = Repository::at(&at)
        .expect("opens")
        .worktree_place("fix/a\"b")
        .expect("a place");
    assert_eq!(next, place.root().join("app.worktrees").join("fix-a-b"));
}

#[test]
fn work_starts_from_what_the_remote_has_when_the_branch_here_is_behind() {
    let place = Place::new();
    let app = place.app();
    let first = git(&app, &["rev-parse", "HEAD"]);
    let second = commit(&app, "second.txt");
    git(&app, &["push", "--quiet"]);
    assert_eq!(place.open().trunk().expect("a branch"), "main");

    git(&app, &["reset", "--quiet", "--hard", &first]);
    assert_eq!(place.open().trunk().expect("a branch"), "origin/main");
    let started = place
        .open()
        .git()
        .start("topic", None, None)
        .expect("starts");
    assert_eq!(started.from.as_deref(), Some("origin/main"));
    assert_eq!(started.worktree.commit, Some(second));
    assert!(
        place
            .open()
            .refs()
            .expect("refs")
            .branches
            .iter()
            .any(|branch| branch.name == "topic" && branch.upstream.is_none()),
        "a branch of another name follows nothing"
    );

    // Where the remote calls another branch its own, that one is it.
    git(&app, &["push", "--quiet", "origin", "main:refs/heads/next"]);
    git(&app, &["fetch", "--quiet"]);
    git(&app, &["remote", "set-head", "origin", "next"]);
    assert_eq!(place.open().trunk().expect("a branch"), "origin/next");
}

#[test]
fn a_branch_that_is_there_is_taken_as_it_is() {
    let place = Place::new();
    let app = place.app();
    git(&app, &["branch", "here"]);
    git(
        &app,
        &["push", "--quiet", "origin", "main:refs/heads/there"],
    );
    git(&app, &["fetch", "--quiet"]);

    let repo = place.open();
    assert_eq!(
        repo.checkout_to_start("here", None).expect("found"),
        Checkout::Branch {
            branch: "here".to_owned()
        }
    );
    assert_eq!(
        repo.checkout_to_start("there", None).expect("found"),
        Checkout::New {
            branch: "there".to_owned(),
            from: "origin/there".to_owned(),
            follow: true
        }
    );
    for name in ["here", "there"] {
        let refused = repo.checkout_to_start(name, Some("main"));
        assert!(
            matches!(&refused, Err(Error::Ref(said)) if said.contains("already")),
            "{refused:?}"
        );
    }
    assert!(repo.checkout_to_start("no..name", None).is_err());

    let started = repo.git().start("there", None, None).expect("starts");
    assert_eq!(
        git(
            Path::new(&started.worktree.path),
            &["rev-parse", "--abbrev-ref", "there@{upstream}"]
        ),
        "origin/there"
    );

    // In two remotes, and which one is meant is not furca's to guess.
    git(&app, &["remote", "add", "fork", "../origin.git"]);
    git(&app, &["push", "--quiet", "origin", "main:refs/heads/both"]);
    git(&app, &["fetch", "--quiet", "--all"]);
    let refused = place.open().checkout_to_start("both", None);
    assert!(
        matches!(&refused, Err(Error::Ref(said)) if said.contains("fork/both, origin/both")),
        "{refused:?}"
    );
}

#[test]
fn a_worktree_goes_whole_and_its_branch_stays() {
    let place = Place::new();
    let tree = place.linked("topic");
    let other = place.linked("other");
    let home = place.root().join("app.worktrees");
    let repo = place.open();
    assert!(repo.worktree_losses(&tree).expect("read").none());
    repo.git().worktree_remove(&tree, false).expect("goes");
    assert!(!Path::new(&tree.path).exists());
    assert!(home.exists(), "the other one is still in it");
    assert!(
        repo.refs()
            .expect("refs")
            .branches
            .iter()
            .any(|branch| branch.name == "topic")
    );

    repo.git().worktree_remove(&other, false).expect("goes");
    assert!(
        !home.exists(),
        "the directory made for them goes with the last"
    );
    assert_eq!(repo.worktrees().expect("a list").len(), 1);
    assert!(
        !git(&place.app(), &["worktree", "list"]).contains("topic"),
        "git has forgotten it"
    );
}

#[test]
fn what_only_a_worktree_holds_is_said_before_it_goes() {
    let place = Place::new();
    let tree = place.linked("topic");
    let at = PathBuf::from(&tree.path);
    std::fs::write(at.join("README.md"), "changed\n").expect("write");
    std::fs::create_dir(at.join("notes")).expect("a folder");
    std::fs::write(at.join("notes/a.txt"), "mine\n").expect("write");
    let repo = place.open();
    assert_eq!(
        repo.worktree_losses(&tree).expect("read"),
        WorktreeLosses {
            changes: 2,
            commits: 0,
            submodules: 0
        }
    );
    let refused = repo.git().worktree_remove(&tree, false);
    assert!(
        matches!(&refused, Err(Error::Unkept { losses, .. }) if losses.changes == 2),
        "{refused:?}"
    );
    assert!(at.join("notes/a.txt").exists(), "nothing went");

    // A commit on no branch there.
    git(&at, &["checkout", "--quiet", "--detach"]);
    commit(&at, "loose.txt");
    let tree = repo.worktree_named("topic").expect("by its directory");
    assert_eq!(tree.branch, None);
    let losses = repo.worktree_losses(&tree).expect("read");
    assert_eq!((losses.changes, losses.commits), (0, 1));
    let said = repo
        .git()
        .worktree_remove(&tree, false)
        .expect_err("refused")
        .to_string();
    assert!(said.contains("holds 1 commit on no branch"), "{said}");

    repo.git().worktree_remove(&tree, true).expect("goes");
    assert!(!at.exists());
}

#[test]
fn a_worktree_that_cannot_go_says_why() {
    let place = Place::new();
    let tree = place.linked("topic");
    let repo = place.open();
    let list = repo.worktrees().expect("a list");
    let refused = |repo: &Repository, tree: &Worktree| match repo.git().worktree_remove(tree, true)
    {
        Err(Error::Worktree(said)) => said,
        other => panic!("not refused: {other:?}"),
    };
    assert!(refused(&repo, &list[0]).contains("the repository itself"));

    let inside = Repository::at(&tree.path).expect("opens");
    let own = inside.worktree_named("topic").expect("by its branch");
    assert!(refused(&inside, &own).contains("remove it from another one"));

    git(
        &place.app(),
        &["worktree", "lock", "--reason", "on a stick", &tree.path],
    );
    let locked = repo.worktree_named(&tree.path).expect("by its path");
    assert_eq!(locked.locked.as_deref(), Some("on a stick"));
    assert!(refused(&repo, &locked).contains("is locked, on a stick"));
    assert!(Path::new(&tree.path).exists());
    assert!(repo.worktree_named("nowhere").is_err());
}

#[test]
fn a_worktree_whose_directory_is_gone_is_forgotten() {
    let place = Place::new();
    let tree = place.linked("topic");
    std::fs::remove_dir_all(&tree.path).expect("deleted by hand");
    let repo = place.open();
    let gone = repo.worktree_named("topic").expect("still listed");
    assert!(gone.missing);
    assert!(repo.worktree_losses(&gone).expect("read").none());

    // Begun again: the branch is here, and its worktree is not.
    repo.git().worktree_remove(&gone, false).expect("forgotten");
    assert_eq!(repo.worktrees().expect("a list").len(), 1);
    let again = repo.git().start("topic", None, None).expect("starts");
    assert!(again.made);
    assert_eq!(again.from, None, "the branch was there");
}

/// A junction - what a `node_modules` is made of on Windows - is a way out of
/// the worktree. git walks through one as it deletes, and empties what it
/// points at.
#[cfg(windows)]
#[test]
fn what_a_junction_points_at_outlives_the_worktree() {
    let place = Place::new();
    std::fs::write(place.app().join(".gitignore"), "node_modules\n").expect("write");
    git(&place.app(), &["add", "--all"]);
    git(&place.app(), &["commit", "--quiet", "-m", "chore: ignore"]);
    let store = place.root().join("store");
    std::fs::create_dir(&store).expect("a folder");
    std::fs::write(store.join("kept.txt"), "kept\n").expect("write");

    let tree = place.linked("topic");
    let modules = Path::new(&tree.path).join("node_modules");
    std::fs::create_dir(&modules).expect("a folder");
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(modules.join("pack"))
        .arg(&store)
        .output()
        .expect("cmd runs");
    assert!(made.status.success(), "{made:?}");
    assert!(
        modules.join("pack").join("kept.txt").exists(),
        "it leads there"
    );

    place
        .open()
        .git()
        .worktree_remove(&tree, false)
        .expect("goes");
    assert!(!Path::new(&tree.path).exists());
    assert_eq!(
        std::fs::read_to_string(store.join("kept.txt")).expect("still there"),
        "kept\n"
    );
}

/// Windows will not move a directory a file is open in, and that is what keeps
/// a worktree from going half way.
#[cfg(windows)]
#[test]
fn a_worktree_in_use_is_left_whole() {
    let place = Place::new();
    let tree = place.linked("topic");
    let held = std::fs::File::open(Path::new(&tree.path).join("README.md")).expect("opens");
    let repo = place.open();
    let refused = repo.git().worktree_remove(&tree, false);
    assert!(matches!(refused, Err(Error::InUse { .. })), "{refused:?}");
    assert!(Path::new(&tree.path).join("README.md").exists());
    assert_eq!(repo.worktrees().expect("a list").len(), 2);

    drop(held);
    repo.git().worktree_remove(&tree, false).expect("goes now");
}

#[test]
fn a_submodule_is_brought_to_the_commit_that_is_recorded() {
    let place = Place::new();
    let app = place.app();
    let pinned = place.with_a_submodule();
    let inside = app.join("libs/core");
    let heard = &mut |_: &Progress| {};
    let state = || {
        place
            .open()
            .submodule_states()
            .expect("read")
            .into_iter()
            .next()
            .expect("one")
    };
    assert_eq!(
        (state().ahead, state().behind, state().changes),
        (Some(0), Some(0), 0)
    );
    let moved = place.open().git().submodule_update(&[], false, heard);
    assert!(moved.expect("nothing to do").is_empty());

    // A commit of its own on its branch: ahead, and an update keeps it there.
    let ahead = commit(&inside, "more.txt");
    std::fs::write(inside.join("new.txt"), "mine\n").expect("write");
    let now = state();
    assert_eq!(
        (now.branch.as_deref(), now.ahead, now.behind, now.changes),
        (Some("main"), Some(1), Some(0), 1)
    );
    assert_eq!(now.adrift, 0, "its branch holds it");
    let moved = place
        .open()
        .git()
        .submodule_update(&["libs/core"], false, heard)
        .expect("updates");
    assert_eq!(moved.len(), 1);
    assert_eq!(
        (moved[0].from.as_deref(), moved[0].to.as_str()),
        (Some(ahead.as_str()), pinned.as_str())
    );
    assert!(
        inside.join("new.txt").exists(),
        "what was not committed stays"
    );

    // The same on no branch, which the update left it on: it would be lost.
    commit(&inside, "loose.txt");
    assert_eq!(state().adrift, 1);
    let refused = place.open().git().submodule_update(&[], false, heard);
    assert!(
        matches!(&refused, Err(Error::Adrift { path, commits: 1 }) if path == "libs/core"),
        "{refused:?}"
    );
    place
        .open()
        .git()
        .submodule_update(&[], true, heard)
        .expect("asked for");
    assert_eq!(git(&inside, &["rev-parse", "HEAD"]), pinned);
    assert!(
        place
            .open()
            .git()
            .submodule_update(&["libs/none"], false, heard)
            .is_err()
    );
}

/// git clones a submodule from a path on this machine only when its global
/// configuration or its environment allows that, and a test must not change
/// either for the ones beside it: this one runs itself again in a process
/// that has the configuration it needs.
#[test]
fn a_new_worktree_has_its_submodules_cloned_when_asked() {
    const INNER: &str = "FURCA_TEST_FILES_ALLOWED";
    if std::env::var_os(INNER).is_none() {
        let dir = tempfile::tempdir().expect("temp dir");
        let config = dir.path().join("gitconfig");
        std::fs::write(
            &config,
            "[protocol \"file\"]
	allow = always
",
        )
        .expect("write");
        let ran = Command::new(std::env::current_exe().expect("this test"))
            .args([
                "--exact",
                "a_new_worktree_has_its_submodules_cloned_when_asked",
            ])
            .env(INNER, "1")
            .env("GIT_CONFIG_GLOBAL", &config)
            .output()
            .expect("runs");
        assert!(
            ran.status.success(),
            "{}{}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        return;
    }

    let place = Place::new();
    let pinned = place.with_a_submodule();
    let tree = place.linked("topic");
    let there = Repository::at(&tree.path).expect("opens");
    let module = &there.submodules().expect("a list")[0];
    assert_eq!(module.checked_out, None, "git leaves that to be asked for");

    let moved = there
        .git()
        .submodule_update(&[], false, &mut |_| {})
        .expect("clones");
    assert_eq!(moved.len(), 1);
    assert_eq!(
        (moved[0].from.as_deref(), moved[0].to.as_str()),
        (None, pinned.as_str())
    );
    let repo = place.open();
    let tree = repo.worktree_named("topic").expect("there");
    assert_eq!(
        repo.worktree_losses(&tree).expect("read").submodules,
        1,
        "its repository is in the worktree's"
    );
    assert!(repo.git().worktree_remove(&tree, false).is_err());
    repo.git().worktree_remove(&tree, true).expect("asked for");
    assert_eq!(repo.worktrees().expect("a list").len(), 1);
}
