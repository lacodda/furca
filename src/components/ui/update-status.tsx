import type { ReactNode } from 'react'
import { cn, type HeadingLevel } from 'dowel-ui'
import { spinnerVariants } from './spinner'

/*
 * UpdateStatus - which version this is, and whether there is a newer one.
 *
 * The top of a product's Updates screen, and the same in every product of the
 * line: the name and the version in the face a version is read in, the day it
 * came out, one line saying where it stands, when that was last checked, and
 * the buttons under it.
 *
 * The line has four states and one of them is usually missing. A check that
 * could not be made - offline, or the page of releases is down - is not "this
 * is the latest version", and a product that says so to somebody three
 * releases behind has told them to stop looking. `unknown` is that state, and
 * it has a sign of its own.
 *
 * It is a live region from the start, so the answer to "Check for updates" is
 * read out where the person pressed, without the focus going anywhere.
 */

/** What is known of a newer version. */
export type UpdateState = 'checking' | 'latest' | 'newer' | 'unknown'

export interface UpdateStatusProps {
  /** Over the version: "Installed". */
  heading: string
  /** The product's name, as it is written. */
  name: string
  /** The version that is running. */
  version: string
  /** Beside it, in the product's words: when it came out. */
  released?: ReactNode
  /** What is known: `unknown` is a check that could not be made, which is not
   * the same as having the newest. */
  state: UpdateState
  /** The state in words: "This is the latest version." */
  said: ReactNode
  /** When it was last checked, in words. */
  checked?: ReactNode
  /** The buttons: what is new, check again. */
  children?: ReactNode
  /** Where `heading` stands in the page's outline: `2` by default. */
  level?: HeadingLevel
  className?: string
}

const SIGNS: Record<Exclude<UpdateState, 'checking'>, { ink: string; path: ReactNode }> = {
  latest: { ink: 'text-good', path: <path d="m9 12 2 2 4-4" /> },
  newer: { ink: 'text-info', path: <path d="m16 12-4-4-4 4M12 16V8" /> },
  unknown: { ink: 'text-warn', path: <path d="M12 8v4M12 16h.01" /> },
}

function Sign({ state }: { state: UpdateState }) {
  if (state === 'checking') {
    return <span aria-hidden className={cn(spinnerVariants({ size: 'md', tone: 'dim' }), 'shrink-0 border-r-transparent')} />
  }
  const { ink, path } = SIGNS[state]
  return (
    <svg
      aria-hidden
      viewBox="0 0 24 24"
      className={cn('size-4 shrink-0', ink)}
      fill="none"
      stroke="currentColor"
      strokeWidth={1.75}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <circle cx="12" cy="12" r="10" />
      {path}
    </svg>
  )
}

export function UpdateStatus({
  heading,
  name,
  version,
  released,
  state,
  said,
  checked,
  children,
  level = 2,
  className,
}: UpdateStatusProps) {
  const Heading = `h${level}` as const
  return (
    <section aria-label={heading} className={cn('flex flex-col gap-1.5 text-base text-text', className)}>
      <Heading className="caption m-0">{heading}</Heading>
      <p className="m-0 flex flex-wrap items-baseline gap-x-3">
        <span className="font-mono text-xl">
          {name} {version}
        </span>
        {released !== undefined && <span className="text-sm text-faint">{released}</span>}
      </p>
      <p role="status" className="m-0 flex items-center gap-2">
        <Sign state={state} />
        <span className="min-w-0">{said}</span>
      </p>
      {checked !== undefined && <p className="m-0 text-sm text-faint">{checked}</p>}
      {children !== undefined && <div className="flex flex-wrap gap-2 pt-1.5">{children}</div>}
    </section>
  )
}
