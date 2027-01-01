import { invoke, type Channel } from '@tauri-apps/api/core'
import type { AbsorbTarget } from './generated/AbsorbTarget'
import type { Adrift } from './generated/Adrift'
import type { Beginning } from './generated/Beginning'
import type { Begun } from './generated/Begun'
import type { Blame } from './generated/Blame'
import type { Conflict } from './generated/Conflict'
import type { Deleted } from './generated/Deleted'
import type { Details } from './generated/Details'
import type { FastForward } from './generated/FastForward'
import type { Fetched } from './generated/Fetched'
import type { FileChange } from './generated/FileChange'
import type { FileDiff } from './generated/FileDiff'
import type { FileLog } from './generated/FileLog'
import type { Finder } from './generated/Finder'
import type { Found } from './generated/Found'
import type { GitRun } from './generated/GitRun'
import type { GraphAnswer } from './generated/GraphAnswer'
import type { GraphRow } from './generated/GraphRow'
import type { Halfway } from './generated/Halfway'
import type { LastCommit } from './generated/LastCommit'
import type { Layout } from './generated/Layout'
import type { Line } from './generated/Line'
import type { List } from './generated/List'
import type { MessageCheck } from './generated/MessageCheck'
import type { Opened } from './generated/Opened'
import type { Parts } from './generated/Parts'
import type { Picked } from './generated/Picked'
import type { Plan } from './generated/Plan'
import type { Proceed } from './generated/Proceed'
import type { Pulled } from './generated/Pulled'
import type { Pushes } from './generated/Pushes'
import type { Reaching } from './generated/Reaching'
import type { RebasePlan } from './generated/RebasePlan'
import type { RebaseTodo } from './generated/RebaseTodo'
import type { Reconcile } from './generated/Reconcile'
import type { ReleaseState } from './generated/ReleaseState'
import type { Remotes } from './generated/Remotes'
import type { Resolution } from './generated/Resolution'
import type { Seeker } from './generated/Seeker'
import type { Sidebar } from './generated/Sidebar'
import type { Standing } from './generated/Standing'
import type { Stash } from './generated/Stash'
import type { StashAction } from './generated/StashAction'
import type { Stepped } from './generated/Stepped'
import type { SubmodulesUpdated } from './generated/SubmodulesUpdated'
import type { Switched } from './generated/Switched'
import type { TagDeletes } from './generated/TagDeletes'
import type { TagPushes } from './generated/TagPushes'
import type { Tasks } from './generated/Tasks'
import type { UpdateChannel } from './generated/UpdateChannel'
import type { UpdateOffer } from './generated/UpdateOffer'
import type { UpdateProgress } from './generated/UpdateProgress'
import type { UpdateStanding } from './generated/UpdateStanding'
import type { WindowState } from './generated/WindowState'
import type { WorktreeLosses } from './generated/WorktreeLosses'
import type { ZoomStep } from './generated/ZoomStep'

/*
 * The commands of furca-desktop, typed. The shapes are generated from the
 * Rust types (ADR 0009); this file only names the calls, so a renamed
 * argument is one place to change and the compiler finds the rest.
 *
 * The store is the one truth about the tabs: every call that changes them
 * returns the state the window draws next.
 */

export const api = {
  windowState: () => invoke<WindowState>('window_state'),
  openTab: (path: string) => invoke<WindowState>('open_tab', { path }),
  closeTab: (index: number) => invoke<WindowState>('close_tab', { index }),
  activateTab: (index: number) => invoke<WindowState>('activate_tab', { index }),
  moveTab: (from: number, to: number) => invoke<WindowState>('move_tab', { from, to }),
  saveSession: (name: string) => invoke<WindowState>('save_session', { name }),
  openSession: (name: string) => invoke<Opened>('open_session', { name }),
  deleteSession: (name: string) => invoke<WindowState>('delete_session', { name }),
  setLayout: (layout: Layout) => invoke<WindowState>('set_layout', { layout }),
  setZoom: (step: ZoomStep) => invoke<WindowState>('set_zoom', { step }),
  openTerminal: (path: string) => invoke<void>('open_terminal', { path }),
  openFolder: (path: string) => invoke<void>('open_folder', { path }),
  line: () => invoke<Line>('line'),
  openLine: () => invoke<Opened>('open_line'),
  sidebar: (path: string) => invoke<Sidebar>('sidebar', { path }),
  standing: (path: string) => invoke<Standing>('standing', { path }),
  maintain: (path: string) => invoke<null>('maintain', { path }),
  /** The graph of `path`, of one branch (a full ref name) or of everything. */
  graph: (path: string, branch: string | null) => invoke<GraphAnswer>('graph', { path, branch }),
  graphRows: (path: string, generation: number, from: number, count: number) =>
    invoke<GraphRow[]>('graph_rows', { path, generation, from, count }),
  graphPosition: (path: string, generation: number, id: string) =>
    invoke<number | null>('graph_position', { path, generation, id }),
  /** Starts a search for `seeker`, stopping its last one; what it finds
   * arrives on `found`, and the answer says who is searching. An empty query
   * only stops. */
  graphFind: (path: string, generation: number, seeker: Seeker, query: string, found: Channel<Found>) =>
    invoke<Finder[]>('graph_find', { path, generation, seeker, query, found }),
  forgetGraph: (path: string) => invoke<null>('forget_graph', { path }),
  /** The commit `id`: who made it, its whole message, the files it changed. */
  details: (path: string, id: string) => invoke<Details>('details', { path, id }),
  /** One file's change, as `details` listed it: both texts and the hunks. */
  fileDiff: (path: string, file: FileChange) => invoke<FileDiff>('file_diff', { path, file }),
  /** The commits that changed `file`, from `revision` down its first parents,
   * newest first and at most `limit`, each with what it did to the file. */
  fileLog: (path: string, revision: string, file: string, limit: number) =>
    invoke<FileLog>('file_log', { path, revision, file, limit }),
  /** `file` as `revision` left it, with the commit that last changed each
   * line; `null` when there is no file there. */
  blame: (path: string, revision: string, file: string) => invoke<Blame | null>('blame', { path, revision, file }),
  /** The paths git tracks, as the index has them. */
  trackedFiles: (path: string) => invoke<string[]>('tracked_files', { path }),
  /** Keeps the working copy of `path` up to date, in place of the one kept
   * now, and reads it whole if it was that one already; `null` keeps none.
   * What it finds arrives as `working-copy` events. */
  watchWorkingCopy: (path: string | null) => invoke<null>('watch_working_copy', { path }),
  /** What the release panel of `path` starts from. */
  releaseState: (path: string) => invoke<ReleaseState>('release_state', { path }),
  /** The next release of `path` and what stands in its way; changes nothing. */
  releasePlan: (path: string) => invoke<Plan>('release_plan', { path }),
  /** What is known of a newer furca, without asking anybody. */
  updateStanding: () => invoke<UpdateStanding>('update_standing'),
  /** Looks for a newer furca: now when `asked`, and otherwise once a day. */
  updateLook: (asked: boolean) => invoke<UpdateStanding>('update_look', { asked }),
  updateFollow: (channel: UpdateChannel) => invoke<UpdateStanding>('update_follow', { channel }),
  updateDaily: (daily: boolean) => invoke<UpdateStanding>('update_daily', { daily }),
  /** Every version since this one and what it brings. */
  updateOffer: () => invoke<UpdateOffer>('update_offer'),
  /** Brings the newer furca down and checks its signature; changes nothing. */
  updateBring: (progress: Channel<UpdateProgress>) => invoke<null>('update_bring', { progress }),
  /** Puts it in place and starts it: on success this is never answered. */
  updateInstall: () => invoke<null>('update_install'),
  /** Starts a run, or carries on the one that stopped, and returns at once:
   * it is heard as `release` events. */
  releaseRun: (path: string, resume: boolean) => invoke<null>('release_run', { path, resume }),
  /** Stages exactly `paths`; the list is heard again afterwards, as every
   * change to the index is. */
  stagePaths: (path: string, paths: string[]) => invoke<null>('stage_paths', { path, paths }),
  /** Stages a whole list, however many rows of it the window was given. */
  stageList: (path: string, list: List) => invoke<null>('stage_list', { path, list }),
  unstagePaths: (path: string, paths: string[]) => invoke<null>('unstage_paths', { path, paths }),
  unstageAll: (path: string) => invoke<null>('unstage_all', { path }),
  /** Stages lines of a file that is not staged: whole hunks, or some of
   * their lines. */
  stageLines: (path: string, file: FileChange, picks: Picked[]) => invoke<null>('stage_lines', { path, file, picks }),
  unstageLines: (path: string, file: FileChange, picks: Picked[]) => invoke<null>('unstage_lines', { path, file, picks }),
  /** Puts lines of a file back as the index has them; nothing keeps what they
   * were, so the window asks first. */
  discardLines: (path: string, file: FileChange, picks: Picked[]) => invoke<null>('discard_lines', { path, file, picks }),
  /** Puts the files `tracked` back as the index has them, and deletes the
   * untracked files `untracked`. */
  discardPaths: (path: string, tracked: string[], untracked: string[]) =>
    invoke<null>('discard_paths', { path, tracked, untracked }),
  /** Discards a whole list, however many rows of it the window was given. */
  discardList: (path: string, list: List) => invoke<null>('discard_list', { path, list }),
  /** Puts every change away, untracked files too; the entry made, or `null`
   * when there was nothing to put away. */
  stashPush: (path: string, message: string | null) => invoke<Stash | null>('stash_push', { path, message }),
  /** Applies, pops or drops a stash entry, if it is the same one still. */
  stashAct: (path: string, stash: Stash, action: StashAction) => invoke<null>('stash_act', { path, stash, action }),
  /** Fetches from the remotes `from` names; how far it has got arrives on
   * `heard`. */
  fetch: (path: string, from: Remotes, prune: boolean, heard: Channel<Reaching>) =>
    invoke<Fetched>('fetch', { path, from, prune, heard }),
  /** Pulls into the current branch from the branch it follows. */
  pull: (path: string, how: Reconcile, heard: Channel<Reaching>) => invoke<Pulled>('pull', { path, how, heard }),
  /** Pushes the current branch to the remotes `to` names, with a lease when
   * `force`; a remote that refuses does not stop the others. */
  push: (path: string, to: Remotes, force: boolean, heard: Channel<Reaching>) =>
    invoke<Pushes>('push', { path, to, force, heard }),
  remoteAdd: (path: string, name: string, url: string) => invoke<null>('remote_add', { path, name, url }),
  /** Renames the remote `name` to `rename` and points it at `url`, whichever
   * of the two changed. */
  remoteEdit: (path: string, name: string, rename: string, url: string) =>
    invoke<null>('remote_edit', { path, name, rename, url }),
  remoteRemove: (path: string, name: string) => invoke<null>('remote_remove', { path, name }),
  remotePrune: (path: string, name: string) => invoke<Fetched>('remote_prune', { path, name }),
  /** Checks out the branch `name`: a local one, or a remote-tracking one as
   * the local branch that follows it. */
  checkout: (path: string, name: string) => invoke<Switched>('checkout', { path, name }),
  /** Checks out the commit `revision` names, on no branch. */
  checkoutDetached: (path: string, revision: string) => invoke<Switched>('checkout_detached', { path, revision }),
  /** Makes the branch `name` at `from`, and checks it out when `checkout`. */
  branchCreate: (path: string, name: string, from: string, checkout: boolean) =>
    invoke<null>('branch_create', { path, name, from, checkout }),
  branchRename: (path: string, from: string, to: string) => invoke<null>('branch_rename', { path, from, to }),
  /** How many commits only the branch `name` holds, which deleting it loses. */
  branchLost: (path: string, name: string) => invoke<number>('branch_lost', { path, name }),
  /** Deletes the branch `name`, which was said to hold `lost` commits nothing
   * else has; one that holds more by now is refused. */
  branchDelete: (path: string, name: string, lost: number) => invoke<Deleted>('branch_delete', { path, name, lost }),
  /** How many commits only the remote branch `name` - `origin/topic` - holds,
   * as last fetched. */
  remoteBranchLost: (path: string, name: string) => invoke<number>('remote_branch_lost', { path, name }),
  /** Deletes the remote branch `name` on its remote, on the same terms; one
   * pushed to since the last fetch is refused as well. */
  remoteBranchDelete: (path: string, name: string, lost: number, heard: Channel<Reaching>) =>
    invoke<Deleted>('remote_branch_delete', { path, name, lost, heard }),
  /** Has the branch `name` follow `upstream`, or nothing for `null`. */
  branchFollow: (path: string, name: string, upstream: string | null) =>
    invoke<null>('branch_follow', { path, name, upstream }),
  /** Tags `target`: annotated with `message`, a plain tag without one. */
  tagCreate: (path: string, name: string, target: string, message: string | null) =>
    invoke<null>('tag_create', { path, name, target, message }),
  /** Pushes the tag `name` to the remotes `to` names, one after another. */
  tagPush: (path: string, name: string, to: Remotes, heard: Channel<Reaching>) =>
    invoke<TagPushes>('tag_push', { path, name, to, heard }),
  /** Deletes the tag `name` here, taking it away from `remotes` first. */
  tagDelete: (path: string, name: string, remotes: string[], heard: Channel<Reaching>) =>
    invoke<TagDeletes>('tag_delete', { path, name, remotes, heard }),
  /** The open task cards work can begin from, or why there are none. */
  tasks: (path: string) => invoke<Tasks>('tasks', { path }),
  /** What `start` would do with `name`, and where; changes nothing. */
  startLook: (path: string, name: string, from: string | null) => invoke<Beginning>('start_look', { path, name, from }),
  /** Begins work on the branch `name` in a worktree of its own. A new branch
   * starts at `from`, or at the main one for `null`; `task` is the card that
   * is told the branch. */
  start: (path: string, name: string, from: string | null, task: string | null) =>
    invoke<Begun>('start', { path, name, from, task }),
  /** What removing the worktree at `worktree` would lose. */
  worktreeLosses: (path: string, worktree: string) => invoke<WorktreeLosses>('worktree_losses', { path, worktree }),
  /** Removes the worktree at `worktree`, which was said to lose `losses`, and
   * its tab; one that holds more by now is refused. */
  worktreeRemove: (path: string, worktree: string, losses: WorktreeLosses) =>
    invoke<WindowState>('worktree_remove', { path, worktree, losses }),
  /** Brings the submodules at `paths` - every one for none - to the commits
   * recorded for them, unless that leaves behind commits `left` does not
   * name. */
  submoduleUpdate: (path: string, paths: string[], left: Adrift[], heard: Channel<Reaching>) =>
    invoke<SubmodulesUpdated>('submodule_update', { path, paths, left, heard }),
  /** Merges `name` - a branch, a remote branch, a tag, a commit - into the
   * branch `HEAD` is on; one that meets a conflict stops halfway. */
  merge: (path: string, name: string, ff: FastForward) => invoke<Stepped>('merge', { path, name, ff }),
  /** Applies the change `commit` made onto `HEAD`, as a new commit. */
  cherryPick: (path: string, commit: string) => invoke<Stepped>('cherry_pick', { path, commit }),
  /** Undoes the change `commit` made, with a new commit. */
  revert: (path: string, commit: string) => invoke<Stepped>('revert', { path, commit }),
  /** Continues, skips or aborts the operation halfway. */
  proceed: (path: string, how: Proceed) => invoke<Stepped>('proceed', { path, how }),
  /** The operation halfway here, if any. */
  halfway: (path: string) => invoke<Halfway | null>('halfway', { path }),
  /** The conflict at `file`: its three sides, and its lines in blocks. */
  conflict: (path: string, file: string) => invoke<Conflict>('conflict', { path, file }),
  /** Resolves the conflict at `file` as `how` says, and stages it. */
  resolve: (path: string, file: string, how: Resolution) => invoke<null>('resolve', { path, file, how }),
  /** Replays the commits `HEAD` has and `onto` does not on `onto`; one that
   * meets a conflict stops halfway. */
  rebase: (path: string, onto: string) => invoke<Stepped>('rebase', { path, onto }),
  /** The commits a rebase onto `onto` would replay, oldest first; with
   * `null`, every commit from the first. */
  rebasePlan: (path: string, onto: string | null) => invoke<RebasePlan>('rebase_plan', { path, onto }),
  /** Replays the commits of the plan for `onto` as `todo` says: it names
   * every one of them once. */
  rebaseInteractive: (path: string, onto: string | null, todo: RebaseTodo[]) =>
    invoke<Stepped>('rebase_interactive', { path, onto, todo }),
  /** Makes one commit of `commit` and every commit after it; with `null`,
   * under their messages one after another. */
  squash: (path: string, commit: string, message: string | null) => invoke<Stepped>('squash', { path, commit, message }),
  /** Puts what is staged into `commit`, and replays the commits after it. */
  absorb: (path: string, commit: string) => invoke<Stepped>('absorb', { path, commit }),
  /** Puts lines of a file that is not staged into `commit`. */
  absorbLines: (path: string, file: FileChange, picks: Picked[], commit: string) =>
    invoke<Stepped>('absorb_lines', { path, file, picks, commit }),
  /** The commits a change can be absorbed into, newest first; with `file`,
   * each says whether it changed that file. */
  absorbTargets: (path: string, file: string | null) => invoke<AbsorbTarget[]>('absorb_targets', { path, file }),
  /** The message git prepared for the commit that finishes what is halfway. */
  preparedMessage: (path: string) => invoke<Parts | null>('prepared_message', { path }),
  /** The types of the convention, as the core keeps them. */
  commitTypes: () => invoke<string[]>('commit_types'),
  /** Reads `message`, and asks the repository's own `commit-msg` hook of it. */
  checkMessage: (path: string, message: string) => invoke<MessageCheck>('check_message', { path, message }),
  /** Commits what is staged, or puts it in the last commit; the new commit's id. */
  commit: (path: string, message: string, amend: boolean) => invoke<string>('commit', { path, message, amend }),
  lastCommit: (path: string) => invoke<LastCommit>('last_commit', { path }),
  /** Whether the Claude Code CLI is on this machine to draft a message. */
  draftAvailable: () => invoke<boolean>('draft_available'),
  draftMessage: (path: string) => invoke<Parts>('draft_message', { path }),
  /** What git the window has had run in `path`, oldest first. */
  consoleLog: (path: string) => invoke<GitRun[]>('console_log', { path }),
  /** Tells a measurement the window reached `stage`; nothing otherwise. The
   * stages between the start and the first frame say where a slow start
   * spent its time; the two diff stages time the first diff opened, with
   * `steps` between them, each so many milliseconds ago. */
  measured: (
    stage: 'script' | 'state' | 'read' | 'first-frame' | 'settled' | 'diff-asked' | 'diff-shown',
    steps: readonly (readonly [string, number])[] = [],
  ) => invoke<null>('measured', { stage, steps }),
}

/** A command's failure as the window shows it: Tauri hands over the Rust
 * error's message as a plain string. */
export function failure(cause: unknown): string {
  return typeof cause === 'string' ? cause : cause instanceof Error ? cause.message : String(cause)
}
