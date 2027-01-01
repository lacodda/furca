import { useRef, type ReactNode } from 'react'
import { cn } from 'dowel-ui'
import { Button } from './button'
import { Dialog, DialogActions, DialogBody, DialogDescription, DialogHeader, DialogPopup, DialogTitle } from './dialog'

/*
 * ChannelDialog - the question asked before a product changes the line of
 * releases it is updated from.
 *
 * Going to the early builds and coming back are not the same question. On the
 * way there the choice is what somebody has just asked for, and the window
 * lists what they should know. On the way back the older version cannot open
 * what the newer one has written: `recommend="stay"` makes staying the answer
 * that stands out, and each point carries a title because there it is one of
 * the ways out.
 *
 * Either way it opens with the focus on the answer that changes nothing, so an
 * Enter already on its way does no harm.
 */

export interface ChannelPoint {
  /** The product's own icon for it: a copy, a way back, a warning. */
  icon?: ReactNode
  /** Given, the point is one of the ways out and stands in a box of its own. */
  title?: ReactNode
  text: ReactNode
}

export interface ChannelDialogProps {
  /** Whether it is being asked. */
  open: boolean
  /** Called with `false` by the answer that stays, by Escape and by a press
   * outside. */
  onOpenChange: (open: boolean) => void
  /** "Move to the alpha channel?" */
  title: ReactNode
  /** Why it is asked at all, when the title does not say. */
  description?: ReactNode
  /** What to know before going, or the ways out: an icon and a line each. */
  points: readonly ChannelPoint[]
  /** What is kept, and the path it is kept at. */
  copies?: { said: ReactNode; where: ReactNode }
  /** The last line, in small: what does not change. */
  footnote?: ReactNode
  /** The two answers. */
  labels: {
    /** The answer that changes nothing: "Stay on stable". */
    stay: string
    /** "Move to alpha" */
    go: string
  }
  /** The other answer was given. */
  onGo: () => void
  /** Which answer stands out. `stay` where going costs what is on the screen. */
  recommend?: 'go' | 'stay'
  /** It is being done: neither answer is taken, and the window stays. */
  pending?: boolean
  /** Why it was not done. */
  error?: ReactNode
  /** Where to portal to, as `DialogPopup` takes it. */
  container?: Parameters<typeof DialogPopup>[0]['container']
}

export function ChannelDialog({
  open,
  onOpenChange,
  title,
  description,
  points,
  copies,
  footnote,
  labels,
  onGo,
  recommend = 'go',
  pending = false,
  error,
  container,
}: ChannelDialogProps) {
  const stay = useRef<HTMLButtonElement>(null)
  const answers = {
    stay: (
      <Button
        key="stay"
        ref={stay}
        variant={recommend === 'stay' ? 'primary' : 'ghost'}
        disabled={pending}
        onClick={() => onOpenChange(false)}
      >
        {labels.stay}
      </Button>
    ),
    go: (
      <Button key="go" variant={recommend === 'go' ? 'primary' : 'ghost'} disabled={pending} onClick={onGo}>
        {labels.go}
      </Button>
    ),
  }
  return (
    <Dialog open={open} onOpenChange={(next) => (next || !pending) && onOpenChange(next)}>
      <DialogPopup container={container} initialFocus={stay} className="w-[min(35rem,calc(100vw-2rem))]">
        <DialogHeader>
          <DialogTitle className="text-xl">{title}</DialogTitle>
          {description !== undefined && <DialogDescription className="text-base">{description}</DialogDescription>}
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4 text-base">
          <ul className="m-0 flex list-none flex-col gap-2.5 p-0">
            {points.map(({ icon, title: way, text }, at) => (
              <li
                key={at}
                className={cn(
                  'flex items-start gap-2.5 [&_svg]:mt-0.5 [&_svg]:shrink-0 [&_svg]:text-dim [&_svg:not([class*=size-])]:size-4',
                  way !== undefined && 'rounded-md border border-line bg-soft px-3 py-2.5',
                )}
              >
                {icon}
                {way === undefined ? (
                  <span className="min-w-0">{text}</span>
                ) : (
                  <span className="flex min-w-0 flex-col">
                    <span className="font-semibold">{way}</span>
                    <span className="text-sm text-dim">{text}</span>
                  </span>
                )}
              </li>
            ))}
          </ul>
          {copies !== undefined && (
            <div className="rounded-md border border-line bg-soft px-3 py-2.5 text-sm">
              <p className="m-0 text-dim">{copies.said}</p>
              <p className="m-0 font-mono break-all">{copies.where}</p>
            </div>
          )}
          {footnote !== undefined && <p className="m-0 text-sm text-faint">{footnote}</p>}
          {error !== undefined && (
            <p role="alert" className="m-0 text-bad">
              {error}
            </p>
          )}
        </DialogBody>
        {/* The answer that stands out is where the eye leaves the text. */}
        <DialogActions>{recommend === 'go' ? [answers.stay, answers.go] : [answers.go, answers.stay]}</DialogActions>
      </DialogPopup>
    </Dialog>
  )
}
