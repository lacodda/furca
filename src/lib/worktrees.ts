import type { Sidebar } from './generated/Sidebar'
import type { Submodule } from './generated/Submodule'
import type { Task } from './generated/Task'
import type { Worktree } from './generated/Worktree'
import { short } from './names'

/*
 * What the window says of worktrees, submodules and task cards: sums with no
 * React in them, tested on their own. What each thing means is furca-core's
 * (ADR 0027).
 */

/** The other worktree the branch `name` is checked out in - for a remote
 * branch, the local one of its name, which is what a checkout of it means. git
 * checks a branch out in one at a time, so the window goes there instead. */
export function elsewhere(sidebar: Sidebar, name: string): Worktree | undefined {
  const here = sidebar.refs.branches.some((branch) => branch.name === name)
  const remote = here ? undefined : sidebar.refs.remote_branches.find((branch) => branch.name === name)?.remote
  const local = remote == null ? name : name.slice(remote.length + 1)
  return sidebar.worktrees.find((tree) => tree.branch === local && !tree.current && !tree.missing)
}

/** The worktrees the column lists: all of them once there is more than the
 * one being looked at, which says nothing by itself. */
export function listed(sidebar: Sidebar): Worktree[] {
  return sidebar.worktrees.length > 1 ? sidebar.worktrees : []
}

/** What a worktree is called: the branch in it, or the commit it is on. */
export function worktreeName(tree: Worktree): string {
  return tree.branch ?? (tree.commit === null ? directory(tree.path) : short(tree.commit))
}

/** The last part of a path, whichever way its slashes go. */
export function directory(path: string): string {
  return path.split(/[\\/]/).findLast((part) => part !== '') ?? path
}

/** Why a worktree cannot be removed, as the key of the words for it; `null`
 * when it can. */
export function fixed(tree: Worktree): 'main' | 'current' | 'locked' | null {
  if (tree.main) return 'main'
  if (tree.current) return 'current'
  return tree.locked === null ? null : 'locked'
}

/** Whether an update would move a submodule: it is not checked out, or is on
 * a commit other than the one recorded. */
export function behind(module: Submodule): boolean {
  return module.recorded !== null && module.checked_out !== module.recorded
}

/** The branch a card is begun on: its own, or the one proposed for it. */
export function branchOf(task: Task): string {
  return task.branch ?? task.proposed
}

/** The cards every word of `query` is in - in the key, the title or the
 * branch - in the order they came in. */
export function cardsFor(tasks: readonly Task[], query: string): Task[] {
  const words = query.toLowerCase().split(/[\s/]+/).filter((word) => word !== '')
  return tasks.filter((task) => {
    const text = `${task.key} ${task.title} ${branchOf(task)}`.toLowerCase()
    return words.every((word) => text.includes(word))
  })
}
