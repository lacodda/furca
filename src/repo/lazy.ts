import { useEffect, useState } from 'react'

/*
 * A part of the window fetched the first time it is drawn: the drawings that
 * carry CodeMirror, which is the largest thing the window has, and which the
 * first frame needs none of.
 *
 * Not `lazy` and `Suspense`: React holds back what a boundary reveals for
 * 300 ms after it drew the fallback, so that spinners do not flash - and a
 * first diff worth 90 ms of work took 400. A failed fetch is thrown for the
 * error boundary around the drawing, as `lazy` would.
 */

export interface LazyModule<M> {
  /** Fetches it, once: every call after the first has the same answer. */
  load: () => Promise<M>
  /** The module once it is here, `null` until then. */
  useModule: () => M | null
}

export function lazyModule<M>(fetch: () => Promise<M>): LazyModule<M> {
  let loaded: M | null = null
  let fetching: Promise<M> | null = null
  const load = () => {
    fetching ??= fetch().then(
      (module) => {
        loaded = module
        return module
      },
      (cause: unknown) => {
        // A fetch that failed is tried again by the next drawing that asks.
        fetching = null
        throw cause
      },
    )
    return fetching
  }
  const useModule = (): M | null => {
    const [module, setModule] = useState(loaded)
    const [failed, setFailed] = useState<{ cause: unknown } | null>(null)
    useEffect(() => {
      if (module !== null) return
      let current = true
      load().then(
        (fetched) => {
          if (current) setModule(fetched)
        },
        (cause: unknown) => {
          if (current) setFailed({ cause })
        },
      )
      return () => {
        current = false
      }
    }, [module])
    if (failed !== null) throw failed.cause
    return module
  }
  return { load, useModule }
}
