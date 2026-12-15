import { useSyncExternalStore } from 'react'

/** Below this width, in CSS pixels, the layout is the narrow one (module 13): bottom navigation. */
export const NARROW_BELOW = 600

function subscribe(onChange: () => void) {
  window.addEventListener('resize', onChange)
  return () => window.removeEventListener('resize', onChange)
}

function snapshot() {
  return window.innerWidth < NARROW_BELOW
}

/**
 * Whether the window is narrower than 600 px. The layout is chosen by width, never by platform, so
 * a narrow desktop window gets the phone layout and a test sets `innerWidth` to choose.
 */
export function useNarrow(): boolean {
  return useSyncExternalStore(subscribe, snapshot, () => false)
}
