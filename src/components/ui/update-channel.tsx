import { useId, type ReactNode } from 'react'
import { cn, type HeadingLevel } from 'dowel-ui'
import { RadioCard, RadioGroup } from './radio-group'

/*
 * UpdateChannel - which line of a product's releases this machine is given.
 *
 * The stable one, or the early builds of the next major as well. Two cards
 * rather than a switch: "alpha: on" says nothing of what comes of it, and what
 * comes of it - rawness, and data an older version cannot read - is the whole
 * of the choice.
 *
 * The product holds the answer. A press on the other card calls
 * `onValueChange` and moves nothing by itself, so the product can ask first -
 * with ChannelDialog - and the card in force is still the one that is true
 * while the question stands.
 */

export type Channel = 'stable' | 'alpha'

export interface UpdateChannelProps {
  /** The channel in force. */
  value: Channel
  /** The other card was pressed. Nothing moves until `value` does. */
  onValueChange: (channel: Channel) => void
  /** While the answer is being written down. */
  disabled?: boolean
  /** The words: the choice's name, and a title and a line for each card. */
  labels: {
    /** Names the choice: "Update channel". */
    heading: string
    stable: { title: ReactNode; hint: ReactNode }
    alpha: { title: ReactNode; hint: ReactNode }
  }
  /** Under the cards: how an update is put in, and where it is turned off. */
  children?: ReactNode
  /** Where the heading stands in the page's outline: `2` by default. */
  level?: HeadingLevel
  className?: string
}

export function UpdateChannel({
  value,
  onValueChange,
  disabled,
  labels,
  children,
  level = 2,
  className,
}: UpdateChannelProps) {
  const id = useId()
  const Heading = `h${level}` as const
  return (
    <div className={cn('flex flex-col gap-2 text-base', className)}>
      <Heading id={id} className="caption m-0">
        {labels.heading}
      </Heading>
      <RadioGroup
        aria-labelledby={id}
        value={value}
        disabled={disabled}
        onValueChange={(channel) => onValueChange(channel as Channel)}
      >
        <RadioCard value="stable" title={labels.stable.title}>
          {labels.stable.hint}
        </RadioCard>
        <RadioCard value="alpha" title={labels.alpha.title}>
          {labels.alpha.hint}
        </RadioCard>
      </RadioGroup>
      {children !== undefined && <p className="m-0 mt-3 text-sm text-faint">{children}</p>}
    </div>
  )
}
