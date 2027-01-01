import { amending, committing } from './commit-form'
import { releasing } from './release'
import { runsNow, type Doing } from './remote'

/** Something the window is having done that its end would cut short. */
export interface GoingOn {
  path: string
  doing: Doing | 'commit' | 'amend' | 'release'
}

/** What is going on now, in every repository the window has open or had: a
 * commit waits for its hooks and a push for its remote whichever tab is in
 * front. */
export function goingOn(): GoingOn[] {
  return [
    ...committing().map((path): GoingOn => ({ path, doing: 'commit' })),
    ...amending().map((path): GoingOn => ({ path, doing: 'amend' })),
    ...runsNow(),
    ...releasing().map((path): GoingOn => ({ path, doing: 'release' })),
  ]
}
