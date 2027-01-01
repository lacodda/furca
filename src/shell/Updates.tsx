import { useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { openUrl } from '@tauri-apps/plugin-opener'
import { Archive, ArrowDownToLine, FolderGit2, RotateCw, TriangleAlert } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ChannelDialog } from '@/components/ui/channel-dialog'
import { Checkbox } from '@/components/ui/checkbox'
import { CopyButton } from '@/components/ui/copy-button'
import { Dialog, DialogActions, DialogBody, DialogClose, DialogHeader, DialogPopup, DialogTitle } from '@/components/ui/dialog'
import type { ReleaseNote } from '@/components/ui/release-notes'
import { UpdateChannel } from '@/components/ui/update-channel'
import { UpdateDialog, type UpdateProgress } from '@/components/ui/update-dialog'
import { UpdateStatus, type UpdateState } from '@/components/ui/update-status'
import { useAsked } from '@/lib/asked'
import type { UpdateOffer } from '@/lib/generated/UpdateOffer'
import type { UpdateStanding } from '@/lib/generated/UpdateStanding'
import { blocksOf, piecesOf } from '@/lib/release-notes'
import {
  closeUpdates,
  followChannel,
  lookDaily,
  lookForUpdates,
  showOffer,
  takeUpdate,
  useUpdates,
  type Refusal,
  type Stage,
} from '@/lib/updates'
import { directory } from '@/lib/worktrees'

/**
 * A newer furca, on screen: the mark that says there is one, where this version
 * stands, and the offer that says what the newer one brings and puts it in
 * place. Nothing blinks, nothing opens by itself, and nothing is installed but
 * by the button in the offer.
 */
export function Updates() {
  const asked = useAsked(useUpdates().screen)
  return (
    <>
      {asked('standing') && <StandingDialog />}
      {asked('offer') && <OfferDialog />}
    </>
  )
}

/** The newer version's number, where there is one: the way to what it brings. */
export function UpdateMark({ className }: { className?: string }) {
  const { t } = useTranslation()
  const newer = useUpdates().standing?.newer
  if (newer == null) return null
  return (
    <Button
      variant="icon"
      size="xs"
      title={t('updates.whatIsNew', { version: newer })}
      className={className}
      onClick={() => void showOffer()}
    >
      <ArrowDownToLine aria-hidden />
      <span className="font-mono">{newer}</span>
    </Button>
  )
}

/** Where this version stands. A look that got no answer is not "this is the
 * latest version": said to somebody three versions behind, it tells them to
 * stop looking. */
function useSaid(standing: UpdateStanding, asking: boolean, problem: string | null): [UpdateState, string] {
  const { t } = useTranslation()
  if (asking) return ['checking', t('updates.asking')]
  if (problem !== null) return ['unknown', problem]
  if (standing.newer !== null) return ['newer', t('updates.out', { version: standing.newer })]
  if (standing.answered === null) return ['unknown', t('updates.notChecked')]
  return ['latest', t('updates.latest')]
}

function StandingDialog() {
  const { t } = useTranslation()
  const { screen, standing } = useUpdates()
  return (
    <Dialog open={screen === 'standing'} onOpenChange={(open) => !open && closeUpdates()}>
      <DialogPopup size="md">
        <DialogHeader>
          <DialogTitle>{t('updates.title')}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-5">{standing !== null && <StandingBody standing={standing} />}</DialogBody>
        <DialogActions>
          <DialogClose render={<Button variant="ghost" />}>{t('updates.close')}</DialogClose>
        </DialogActions>
      </DialogPopup>
    </Dialog>
  )
}

function StandingBody({ standing }: { standing: UpdateStanding }) {
  const { t, i18n } = useTranslation()
  const { asking, problem } = useUpdates()
  const [question, setQuestion] = useState(false)
  const [state, said] = useSaid(standing, asking, problem)
  const answered =
    standing.answered === null
      ? null
      : new Date(standing.answered * 1000).toLocaleString(i18n.language, { dateStyle: 'medium', timeStyle: 'short' })
  return (
    <>
      <UpdateStatus
        heading={t('updates.installed')}
        level={3}
        name="furca"
        version={standing.version}
        state={state}
        said={said}
        checked={answered === null ? undefined : t(problem === null ? 'updates.checked' : 'updates.answered', { when: answered })}
      >
        {standing.newer !== null && (
          <Button variant="primary" onClick={() => void showOffer()}>
            {t('updates.whatIsNew', { version: standing.newer })}
          </Button>
        )}
        <Button disabled={asking} disabledReason={t('updates.asking')} onClick={() => void lookForUpdates()}>
          {t('updates.look')}
        </Button>
      </UpdateStatus>
      <UpdateChannel
        level={3}
        value={standing.channel}
        onValueChange={(channel) => {
          // Early builds are asked about before the first is offered; going
          // back to finished ones loses nothing.
          if (channel === 'alpha') setQuestion(true)
          else void followChannel(channel)
        }}
        labels={{
          heading: t('updates.channel'),
          stable: { title: t('updates.stable'), hint: t('updates.stableHint') },
          alpha: { title: t('updates.alpha'), hint: t('updates.alphaHint') },
        }}
      >
        {standing.early && standing.channel === 'stable' ? t('updates.early') : t('updates.byPress')}
      </UpdateChannel>
      <div className="flex flex-col gap-1">
        <Checkbox checked={standing.daily} onCheckedChange={(daily) => void lookDaily(daily)}>
          {t('updates.daily')}
        </Checkbox>
        <p className="m-0 pl-6 text-xs text-faint">{t('updates.dailyHint')}</p>
      </div>
      <ChannelDialog
        open={question}
        onOpenChange={setQuestion}
        title={t('updates.toAlpha')}
        points={[
          { icon: <TriangleAlert aria-hidden className="text-warn" />, text: t('updates.alphaRough') },
          { icon: <Archive aria-hidden />, text: t('updates.alphaCopy') },
          { icon: <FolderGit2 aria-hidden />, text: t('updates.alphaRepos') },
        ]}
        footnote={t('updates.alphaOffered')}
        labels={{ stay: t('updates.stay'), go: t('updates.go') }}
        onGo={() => {
          setQuestion(false)
          void followChannel('alpha')
        }}
      />
    </>
  )
}

/** `12.4 MB`, as the release page counts them. */
const megabytes = (bytes: number) => (bytes / 1_000_000).toFixed(1)

function useProgress(stage: Stage): UpdateProgress | undefined {
  const { t } = useTranslation()
  if (stage.at === 'offered') return undefined
  if (stage.at === 'restarting') {
    return { icon: <RotateCw aria-hidden />, said: t('updates.restarting'), done: true }
  }
  const { progress } = stage
  return {
    icon: <ArrowDownToLine aria-hidden />,
    said: t('updates.bringing'),
    amount:
      progress === null
        ? undefined
        : progress.whole === null
          ? t('updates.amount', { done: megabytes(progress.done) })
          : t('updates.amountOf', { done: megabytes(progress.done), whole: megabytes(progress.whole) }),
    value: progress?.whole ? (progress.done / progress.whole) * 100 : null,
  }
}

function useRefusal(refused: Refusal | null): string | undefined {
  const { t } = useTranslation()
  if (refused === null) return undefined
  if (refused.why === 'failed') return refused.reason
  const what = refused.what.map(({ path, doing }) => {
    const said = doing === 'commit' || doing === 'amend' || doing === 'release' ? t(`updates.doing.${doing}`) : t(`reach.doing.${doing}`)
    return t('updates.goingOnIn', { doing: said, name: directory(path) })
  })
  return t('updates.goingOn', { what: what.join(', ') })
}

function OfferDialog() {
  const { t } = useTranslation()
  const { screen, standing, offer, stage, refused } = useUpdates()
  const progress = useProgress(stage)
  const error = useRefusal(refused)
  const notes = useNotes(offer)
  const byHand = offer?.by_hand ?? null
  const version = offer?.version ?? standing?.newer ?? ''

  const description =
    offer === null ? (
      refused === null ? (
        t('updates.reading')
      ) : undefined
    ) : byHand === null ? (
      t('updates.press')
    ) : (
      <>
        {t('updates.byHand')}{' '}
        {/* Whole, on as many lines as it takes: it is about to be run. */}
        <span className="mt-2 flex items-start gap-2 rounded-sm bg-soft px-2 py-1.5">
          <code className="min-w-0 flex-1 font-mono text-xs break-all text-text">{byHand}</code>
          <CopyButton value={byHand} label={t('updates.copyCommand')} copiedLabel={t('updates.copied')} className="opacity-100" />
        </span>
      </>
    )

  return (
    <UpdateDialog
      open={screen === 'offer'}
      onOpenChange={(open) => !open && closeUpdates()}
      title={`furca ${version}`}
      description={description}
      releases={notes}
      progress={progress}
      error={error}
      onUpdate={() => void takeUpdate()}
      action={
        offer === null ? (
          <Button variant="primary" disabled disabledReason={t('updates.reading')}>
            {t('updates.update')}
          </Button>
        ) : byHand === null ? undefined : (
          <Button variant="primary" onClick={() => void openUrl(offer.page)}>
            {t('updates.openPage')}
          </Button>
        )
      }
      labels={{
        notes: t('updates.notes'),
        cancel: byHand === null ? t('updates.cancel') : t('updates.close'),
        update: t('updates.update'),
        updating: t('updates.updating'),
      }}
    />
  )
}

/** Every version since this one, newest first, its changelog section drawn. */
function useNotes(offer: UpdateOffer | null): ReleaseNote[] {
  const { i18n } = useTranslation()
  // The changelog says a day and not a moment, so it is the same day everywhere.
  const day = (released: string) => {
    const at = new Date(`${released}T00:00:00`)
    return Number.isNaN(at.getTime()) ? released : at.toLocaleDateString(i18n.language, { dateStyle: 'medium' })
  }
  return (offer?.sections ?? []).map((section) => ({
    version: section.version,
    meta: section.released === null ? undefined : day(section.released),
    children: <Notes text={section.notes} />,
  }))
}

function Notes({ text }: { text: string }) {
  return (
    <div className="flex flex-col gap-2 text-sm text-dim">
      {blocksOf(text).map((block, at) =>
        block.kind === 'list' ? (
          <ul key={at} className="m-0 flex list-disc flex-col gap-1 pl-5">
            {block.items.map((item, nth) => (
              <li key={nth}>
                <Line text={item} />
              </li>
            ))}
          </ul>
        ) : block.kind === 'heading' ? (
          <h4 key={at} className="m-0 text-xs font-medium text-text">
            {block.text}
          </h4>
        ) : (
          <p key={at} className="m-0">
            <Line text={block.text} />
          </p>
        ),
      )}
    </div>
  )
}

function Line({ text }: { text: string }): ReactNode {
  return piecesOf(text).map((piece, at) => {
    switch (piece.kind) {
      case 'code':
        return (
          <code key={at} className="font-mono text-xs text-text">
            {piece.text}
          </code>
        )
      case 'bold':
        return (
          <strong key={at} className="font-medium text-text">
            {piece.text}
          </strong>
        )
      case 'link':
        return (
          <Button key={at} variant="link" title={piece.url} onClick={() => void openUrl(piece.url)}>
            {piece.text}
          </Button>
        )
      default:
        return piece.text
    }
  })
}
