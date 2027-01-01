import { useCallback, useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import { FolderInput } from 'lucide-react'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { useCommands, type Command } from '@/components/ui/commands'
import { EmptyState } from '@/components/ui/empty-state'
import { ProductMark } from '@/components/ui/product-mark'
import { ShortcutsDialog } from '@/components/ui/shortcuts-dialog'
import { ResizeEdges, TitleBar } from '@/components/ui/window-frame'
import { api, failure } from '@/lib/api'
import { afterFirstFrame, firstFrameOut } from '@/lib/first-frame'
import type { Layout } from '@/lib/generated/Layout'
import type { Line } from '@/lib/generated/Line'
import type { Opened } from '@/lib/generated/Opened'
import type { WindowState } from '@/lib/generated/WindowState'
import type { ZoomStep } from '@/lib/generated/ZoomStep'
import { openGraph } from '@/lib/graph'
import { bound, KEYS, TAB_COMMANDS } from '@/lib/keys'
import { measured } from '@/lib/measured'
import { openPalette } from '@/lib/palette'
import { answerForTabs } from '@/lib/tabs'
import { forget, listenForMaintenance, listenForRefs, readAll, refresh, sidebars } from '@/lib/repos'
import { listenForConsole } from '@/lib/console'
import { listenForWorkingCopy } from '@/lib/working'
import { keepLooking, lookForUpdates, showUpdates } from '@/lib/updates'
import { ACTUAL_SIZE } from '@/lib/zoom'
import { Home } from '@/home/Home'
import { preloadDiff } from '@/repo/DiffPane'
import { RepoView } from '@/repo/RepoView'
import { OpenMenu, type OpenActions } from '@/shell/OpenMenu'
import { Palette } from '@/shell/Palette'
import { RepoTabs } from '@/shell/RepoTabs'
import { SaveSession } from '@/shell/SaveSession'
import { Splash } from '@/shell/Splash'
import { Updates } from '@/shell/Updates'

const inTauri = () => '__TAURI_INTERNALS__' in window

type Boot = { state: WindowState } | { error: string }

/**
 * The window: the splash while it opens what was open, then the shell.
 *
 * The splash stays until the tab in front has its column and the first rows
 * of its graph read, so the first frame of the shell is a repository rather
 * than a spinner inside one - the open and the first read are what the
 * splash is there to cover.
 */
export default function App() {
  const { t } = useTranslation()
  const [boot, setBoot] = useState<Boot | null>(null)
  const [status, setStatus] = useState(() => t('splash.opening'))

  useEffect(() => {
    let cancelled = false
    api.windowState().then(
      async (state) => {
        measured('state')
        const front = state.active === null ? undefined : state.tabs[state.active]
        if (front) {
          setStatus(t('splash.reading', { name: front.name }))
          await Promise.all([sidebars.load(front.path), openGraph(front.path)])
          measured('read')
        }
        if (!cancelled) setBoot({ state })
      },
      (cause: unknown) => {
        if (!cancelled) setBoot({ error: failure(cause) })
      },
    )
    return () => {
      cancelled = true
    }
  }, [t])

  if (boot === null) return <Splash status={status} />
  if ('error' in boot) {
    return (
      <div className="flex h-full items-center justify-center p-8">
        <EmptyState variant="error" title={t('shell.broken')} body={boot.error} />
      </div>
    )
  }
  return <Shell initial={boot.state} />
}

function Shell({ initial }: { initial: WindowState }) {
  const { t } = useTranslation()
  const [state, setState] = useState(initial)
  const [line, setLine] = useState<Line | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [dropping, setDropping] = useState(false)
  // The tabs closed while the window is open, the last one last: what
  // Ctrl+Shift+T opens again.
  const [closed, setClosed] = useState<readonly string[]>([])
  const front = state.active === null ? undefined : state.tabs[state.active]

  const apply = useCallback(async (call: Promise<WindowState>) => {
    try {
      setState(await call)
      setNotice(null)
    } catch (cause) {
      setNotice(failure(cause))
    }
  }, [])

  const applyOpened = useCallback(
    async (call: Promise<Opened>) => {
      try {
        const opened = await call
        setState(opened.state)
        setNotice(
          opened.failed.length === 0
            ? null
            : t('shell.notOpened', {
                count: opened.failed.length,
                paths: opened.failed.map((failed) => failed.path).join(', '),
              }),
        )
      } catch (cause) {
        setNotice(failure(cause))
      }
    },
    [t],
  )

  const openPaths = useCallback(
    async (paths: string[], note: string | null = null) => {
      const failed: string[] = []
      for (const path of paths) {
        try {
          setState(await api.openTab(path))
        } catch (cause) {
          failed.push(failure(cause))
        }
      }
      setNotice(failed.length === 0 ? note : failed.join('\n'))
    },
    [],
  )

  // Drawn at once, kept by the store: the store answers with the state it
  // saved, and a refusal is a notice like any other.
  const setLayout = useCallback(
    (layout: Layout) => {
      setState((current) => ({ ...current, layout }))
      void apply(api.setLayout(layout))
    },
    [apply],
  )

  const browse = useCallback(async () => {
    const path = await open({ directory: true, title: t('open.browse') })
    if (typeof path === 'string') await openPaths([path])
  }, [openPaths, t])

  const close = useCallback(
    (index: number) => {
      const tab = state.tabs[index]
      if (tab) {
        forget(tab.path)
        setClosed((before) => [...before.filter((path) => path !== tab.path), tab.path])
      }
      void apply(api.closeTab(index))
    },
    [apply, state.tabs],
  )

  // What a repository's view asks of the tabs: to open a worktree or a
  // submodule of it, and to let go of one that was removed.
  useEffect(
    () =>
      answerForTabs({
        open: (path, note) => void openPaths([path], note),
        gone: (path, state) => {
          forget(path)
          setClosed((before) => before.filter((each) => each !== path))
          setState(state)
        },
      }),
    [openPaths],
  )

  // The last tab closed that is not open again by now.
  const reopenable = closed.findLast((path) => !state.tabs.some((tab) => tab.path === path))
  const reopen = () => {
    if (reopenable === undefined) return
    setClosed((before) => before.filter((path) => path !== reopenable))
    void openPaths([reopenable])
  }

  const activate = useCallback(
    (index: number) => {
      const tab = state.tabs[index]
      if (tab) refresh(tab.path)
      void apply(api.activateTab(index))
    },
    [apply, state.tabs],
  )

  const actions: OpenActions = {
    browse: () => void browse(),
    open: (path) => void openPaths([path]),
    openSession: (name) => void applyOpened(api.openSession(name)),
    openLine: () => void applyOpened(api.openLine()),
    saveSession: () => setSaving(true),
    deleteSession: (name) => void apply(api.deleteSession(name)),
  }

  // After the first frame of the shell: say so to a measurement, then do what
  // must not compete with it - ask the record for the line, let the
  // background work start, and read the tabs behind the one in front.
  //
  // The code a change is drawn with goes before all of it. A window opened on
  // a commit draws its first change at once, and a dozen messages sent first
  // kept that code waiting behind them, for a quarter of the time the change
  // took on a Mac.
  //
  // A frame callback runs before the paint and a task queued from it after,
  // so the task is the first moment the frame is on the screen. Cancelled,
  // not guarded: StrictMode mounts twice, and a "once" flag set by the first
  // mount would stop the second - the one that stays.
  useEffect(() => {
    let task: ReturnType<typeof setTimeout> | undefined
    const frame = requestAnimationFrame(() => {
      task = setTimeout(() => {
        measured('first-frame')
        void preloadDiff().then(() => {
          firstFrameOut()
          api.line().then(setLine, () => setLine(null))
          for (const tab of initial.tabs) void api.maintain(tab.path)
          void readAll(initial.tabs.map((tab) => tab.path)).then(() => measured('settled'))
        })
      }, 0)
    })
    return () => {
      cancelAnimationFrame(frame)
      clearTimeout(task)
    }
  }, [initial.tabs])

  useEffect(() => afterFirstFrame(listenForMaintenance), [])
  useEffect(() => (inTauri() ? afterFirstFrame(keepLooking) : undefined), [])

  // The tab in front is the one whose working copy is kept up to date. Asked
  // once the frame is out, and only once something is listening: an answer
  // before that would reach no one. Going to another tab replaces the watch.
  const frontPath = front?.path ?? null
  useEffect(() => {
    if (!inTauri()) return
    return afterFirstFrame(() => {
      let cancelled = false
      void Promise.all([listenForWorkingCopy(), listenForRefs(), listenForConsole()]).then(() => {
        if (!cancelled) void api.watchWorkingCopy(frontPath)
      })
      return () => {
        cancelled = true
      }
    })
  }, [frontPath])

  // furca started again with a path hands it to this window, which draws
  // the tabs the store now holds.
  useEffect(() => {
    if (!inTauri()) return
    return afterFirstFrame(() => {
      const stop = listen<Opened>('opened', ({ payload }) => {
        void applyOpened(Promise.resolve(payload))
      })
      // A start that handed its paths over between the window reading its
      // state and this listener being there sent its event to no one. The
      // store has the tabs all the same: read it once more, now that nothing
      // after this moment can be missed.
      void stop.then(() => apply(api.windowState()))
      return () => {
        void stop.then((unlisten) => unlisten())
      }
    })
  }, [applyOpened, apply])

  // Coming back to the window reads the tab in front again. The watcher hears
  // what happens meanwhile, but a file system can lose events - a network
  // drive, a sleep - and this is the moment someone looks.
  useEffect(() => {
    if (!inTauri() || !front) return
    const path = front.path
    return afterFirstFrame(() => {
      const stop = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (focused) {
          refresh(path)
          void api.watchWorkingCopy(path)
        }
      })
      return () => {
        void stop.then((unlisten) => unlisten())
      }
    })
  }, [front])

  // A folder dropped on the window opens; a file inside a repository opens
  // the repository around it.
  useEffect(() => {
    if (!inTauri()) return
    return afterFirstFrame(() => {
      const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
        if (payload.type === 'enter' || payload.type === 'over') setDropping(true)
        else if (payload.type === 'leave') setDropping(false)
        else {
          setDropping(false)
          void openPaths(payload.paths)
        }
      })
      return () => {
        void stop.then((unlisten) => unlisten())
      }
    })
  }, [openPaths])

  // The keys of a tabbed window, as a browser has them. dowel reads a letter
  // by its place when the layout does not type Latin, so they work on any
  // keyboard layout.
  const count = state.tabs.length
  const at = state.active
  const tabCommands: Command[] = TAB_COMMANDS.map((id, digit) => ({
    ...bound(t, id),
    // Mod+9 is the last tab, as in every browser; a digit past the last tab
    // goes to the last one.
    run: () => activate(id === 'last-tab' ? count - 1 : Math.min(digit + 1, count) - 1),
    enabled: count > 0,
    whileTyping: true,
    offered: false,
  }))
  /** Opens something beside the window, and says so when it does not open. */
  const beside = (open: (path: string) => Promise<void>) => {
    if (front !== undefined) open(front.path).then(() => setNotice(null), (cause: unknown) => setNotice(failure(cause)))
  }
  const zoom = (step: ZoomStep) => void apply(api.setZoom(step))
  useCommands([
    { ...bound(t, 'palette'), run: () => openPalette(), whileTyping: true, offered: false },
    { ...bound(t, 'terminal'), run: () => beside(api.openTerminal), enabled: front !== undefined, whileTyping: true },
    { ...bound(t, 'folder'), run: () => beside(api.openFolder), enabled: front !== undefined, whileTyping: true },
    { ...bound(t, 'zoom-in'), run: () => zoom('in'), whileTyping: true },
    { ...bound(t, 'zoom-out'), run: () => zoom('out'), whileTyping: true },
    { ...bound(t, 'zoom-actual'), run: () => zoom('actual'), enabled: state.zoom !== ACTUAL_SIZE },
    {
      ...bound(t, 'updates'),
      run: () => {
        showUpdates()
        void lookForUpdates()
      },
    },
    { ...bound(t, 'open'), run: () => void browse(), whileTyping: true },
    { ...bound(t, 'reopen'), run: reopen, enabled: reopenable !== undefined, whileTyping: true },
    {
      ...bound(t, 'close'),
      run: () => {
        if (at !== null) close(at)
      },
      enabled: at !== null,
      whileTyping: true,
    },
    {
      ...bound(t, 'next-tab'),
      run: () => {
        if (at !== null) activate((at + 1) % count)
      },
      enabled: count > 1 && at !== null,
      whileTyping: true,
      offered: false,
    },
    {
      ...bound(t, 'previous-tab'),
      run: () => {
        if (at !== null) activate((at + count - 1) % count)
      },
      enabled: count > 1 && at !== null,
      whileTyping: true,
      offered: false,
    },
    ...tabCommands,
  ])

  return (
    <div className="flex h-full flex-col">
      <ResizeEdges />
      <TitleBar
        mark={<ProductMark product="furca" size={18} />}
        labels={{
          minimize: t('window.minimize'),
          maximize: t('window.maximize'),
          restore: t('window.restore'),
          close: t('window.close'),
        }}
      >
        <RepoTabs
          tabs={state.tabs}
          active={state.active}
          onActivate={activate}
          onClose={close}
          onMove={(from, to) => void apply(api.moveTab(from, to))}
        />
        <OpenMenu state={state} line={line} actions={actions} />
      </TitleBar>

      {notice !== null && (
        <Alert
          role="alert"
          tone="bad"
          className="m-2 mb-0 whitespace-pre-line"
          action={
            <Button variant="ghost" size="xs" onClick={() => setNotice(null)}>
              {t('shell.dismiss')}
            </Button>
          }
        >
          {notice}
        </Alert>
      )}

      <main className="relative min-h-0 flex-1">
        {front ? (
          <RepoView
            key={front.path}
            tab={front}
            layout={state.layout}
            onLayout={setLayout}
            zoom={state.zoom}
            onActualSize={() => zoom('actual')}
          />
        ) : (
          <Home state={state} line={line} actions={actions} />
        )}
        {dropping && (
          <div className="pointer-events-none absolute inset-2 flex flex-col items-center justify-center gap-2 rounded-lg border-2 border-dashed border-accent bg-bg/80 text-sm text-text">
            <FolderInput aria-hidden className="size-6 text-accent" />
            {t('shell.drop')}
          </div>
        )}
      </main>

      <Palette />
      <ShortcutsDialog
        title={t('keys.shortcuts')}
        closeLabel={t('keys.closeSheet')}
        description={t('keys.sheetBody')}
        keys={KEYS.shortcuts.keys[0]}
        group={t(`keys.group.${KEYS.shortcuts.group}`)}
      />

      <Updates />

      <SaveSession
        open={saving}
        sessions={state.sessions}
        onOpenChange={setSaving}
        onSave={(name) => {
          setSaving(false)
          void apply(api.saveSession(name))
        }}
      />
    </div>
  )
}
