import { invoke } from '@tauri-apps/api/core'
import type { PreviewPlace } from '@/bindings/PreviewPlace'
import type { WindowPreview } from '@/bindings/WindowPreview'
import type { Size } from '@/composables/useElementSize'

/** Room the window shows around the previews for their shadow, also their least distance from
    the edges of the screen. */
export const PREVIEW_ROOM = 16

/** The largest size with the shape of `source` that fits in `box`. */
export function fitWithin(source: Size, box: Size): Size {
  if (source.width <= 0 || source.height <= 0) {
    return box
  }
  const scale = Math.min(box.width / source.width, box.height / source.height)
  return { width: source.width * scale, height: source.height * scale }
}

/**
 * Left edge of something `width` wide centred on `centre`, moved as little as needed to stay
 * between `min` and `max`. Wider than that, it starts at `min`.
 */
export function centredWithin(centre: number, width: number, min: number, max: number): number {
  return Math.max(min, Math.min(centre - width / 2, max - width))
}

export function listPreviews(id: string): Promise<WindowPreview[]> {
  return invoke<WindowPreview[]>('app_previews', { id })
}

let shown = false

/** Draws the live windows at `places`; new ones fade in, unless motion is reduced. */
export function showPreviews(places: PreviewPlace[]): void {
  shown = true
  const fade = !window.matchMedia('(prefers-reduced-motion: reduce)').matches
  invoke('show_previews', { places, fade }).catch((error: unknown) => {
    console.error('the previews could not be shown:', error)
  })
}

/** Stops Windows drawing the previews. `always` also clears any left from before a reload. */
export function hidePreviews(always = false): void {
  if (!shown && !always) {
    return
  }
  shown = false
  invoke('hide_previews').catch((error: unknown) => {
    console.error('the previews could not be hidden:', error)
  })
}

export function focusWindow(window: number): void {
  invoke('focus_preview', { handle: window }).catch((error: unknown) => {
    console.error('the window could not be brought to the front:', error)
  })
}

export function closeWindow(window: number): void {
  invoke('close_preview', { handle: window }).catch((error: unknown) => {
    console.error('the window could not be closed:', error)
  })
}
