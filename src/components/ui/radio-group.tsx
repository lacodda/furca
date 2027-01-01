import { useId, type ReactNode } from 'react'
import { Radio as Base } from '@base-ui/react/radio'
import { RadioGroup as BaseGroup } from '@base-ui/react/radio-group'
import { cva, type VariantProps } from 'class-variance-authority'
import { cn } from 'dowel-ui'

/*
 * RadioGroup - one of a few, all of them visible.
 *
 * The rule for reaching for this rather than a Select is whether the options
 * are worth the space: a handful of short choices read faster laid out than
 * hidden behind a trigger, and each one becomes a target rather than a step.
 * Past about five, or when the labels are long, a Select is the honest
 * choice - this is not a Select with more pixels.
 *
 * The group is the control, not the button. That is what the arrow keys
 * follow, what a screen reader announces as one thing with a position in it,
 * and why `Radio` on its own is not exported: a radio outside a group is a
 * checkbox that cannot be unchecked.
 *
 * The dot is drawn rather than native, for the same reason as the tick in
 * Checkbox: a real `<input type=radio>` cannot be styled without
 * `appearance: none`, and after that the dot has to be drawn anyway.
 *
 * `RadioCard` is the same radio where a word is not enough to choose by: a
 * title, a line of what comes of it, and the whole card to press.
 */

export interface RadioGroupProps {
  children: ReactNode
  /** The `value` of the selected radio. Controlled; pair it with `onValueChange`. */
  value?: string
  /** The `value` selected at first, when the group is uncontrolled. */
  defaultValue?: string
  /** Called with the `value` of the radio the reader chose. */
  onValueChange?: (value: string) => void
  /** Disables every radio in the group. */
  disabled?: boolean
  /** Shows the selection but does not let it change. */
  readOnly?: boolean
  /** Marks the group as requiring a choice for form validation. */
  required?: boolean
  /** The field name submitted with a form. */
  name?: string
  /** Lay the options out in a row. For two or three short ones; a column is
   * the default because it stays readable as labels grow. */
  orientation?: VariantProps<typeof radioGroupVariants>['orientation']
  /** The accessible name of the group, when no visible label names it. */
  'aria-label'?: string
  /** The id of a heading that names the group, when it stands outside a Field. */
  'aria-labelledby'?: string
  className?: string
}

/* The layout lives in `cva` rather than in a destructured default, which is
 * how every other primitive here states one. It also keeps the word out of
 * the component's signature: a string default in a props list is how a
 * primitive ends up shipping English, and the gate that watches for that
 * cannot tell an enum value from a label. */
export const radioGroupVariants = cva('flex', {
  variants: {
    orientation: {
      vertical: 'flex-col gap-2',
      horizontal: 'flex-row flex-wrap gap-4',
    },
  },
  defaultVariants: { orientation: 'vertical' },
})

export function RadioGroup({ children, orientation, className, ...props }: RadioGroupProps) {
  return (
    <BaseGroup className={cn(radioGroupVariants({ orientation }), className)} {...props}>
      {children}
    </BaseGroup>
  )
}

/** The ring, as every radio draws it. */
const dotClasses = [
  'flex size-4 shrink-0 items-center justify-center rounded-full border border-edge bg-transparent',
  'transition-colors',
  'not-data-[disabled]:hover:border-accent',
  'data-[checked]:border-accent',
  'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent',
  // Base UI's state, not `:disabled`: the dot is a `<span>`, which the
  // pseudo-class never matches - a bare disabled radio looked enabled.
  'data-[disabled]:cursor-not-allowed',
]

const Dot = () => <Base.Indicator className="size-2 rounded-full bg-accent forced-fill" render={<span />} />

export interface RadioProps {
  /** What the group's `value` becomes when this radio is chosen. */
  value: string
  /** The words next to the dot. Omit only where the option is already on
   * screen beside it - a row of a table - and give `aria-label` instead. */
  children?: ReactNode
  /** Disables this radio alone; the label dims with it. */
  disabled?: boolean
  /** The accessible name, for a radio with no `children`. */
  'aria-label'?: string
  className?: string
}

export function Radio({ value, children, disabled, 'aria-label': ariaLabel, className }: RadioProps) {
  const dot = (
    <Base.Root
      value={value}
      disabled={disabled}
      aria-label={ariaLabel}
      className={cn(
        dotClasses,
        // Alone, the dot is the whole control: it dims itself, and the
        // caller's classes are its own. With words the label does both.
        children === undefined && cn('data-[disabled]:opacity-50', className),
      )}
    >
      <Dot />
    </Base.Root>
  )

  if (children === undefined) return dot

  return (
    <label
      className={cn(
        'flex cursor-pointer items-center gap-2 text-sm text-text',
        'has-[:disabled]:cursor-not-allowed has-[:disabled]:opacity-50',
        className,
      )}
    >
      {dot}
      {children}
    </label>
  )
}

export interface RadioCardProps {
  /** What the group's `value` becomes when this card is chosen. */
  value: string
  /** What is chosen, in a word or two. The radio's name. */
  title: ReactNode
  /** What comes of choosing it, in a line. The radio's description. */
  children?: ReactNode
  /** Disables this card alone; it dims as a whole. */
  disabled?: boolean
  className?: string
}

/** One of a few, where each needs a line to be chosen by: how a product is
 * updated, who may read a page. The card is the target, and the dot in it is
 * the radio. */
export function RadioCard({ value, title, children, disabled, className }: RadioCardProps) {
  const id = useId()
  return (
    <label
      className={cn(
        'flex cursor-pointer items-start gap-2.5 rounded-md border border-line px-3 py-2.5 text-text',
        'transition-colors hover:bg-soft',
        'has-data-[checked]:border-accent has-data-[checked]:bg-accent-soft',
        'has-[:disabled]:cursor-not-allowed has-[:disabled]:opacity-50 has-[:disabled]:hover:bg-transparent',
        className,
      )}
    >
      <Base.Root
        value={value}
        disabled={disabled}
        // The label holds both lines, and read as one name they are a sentence
        // where a word was asked for.
        aria-labelledby={`${id}-title`}
        aria-describedby={children === undefined ? undefined : `${id}-hint`}
        // Level with the first line of the text beside it.
        className={cn(dotClasses, 'mt-0.5')}
      >
        <Dot />
      </Base.Root>
      <span className="flex min-w-0 flex-col">
        <span id={`${id}-title`} className="font-semibold">
          {title}
        </span>
        {children === undefined ? null : (
          <span id={`${id}-hint`} className="text-sm text-dim">
            {children}
          </span>
        )}
      </span>
    </label>
  )
}
