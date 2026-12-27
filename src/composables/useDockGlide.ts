import { shallowRef, watch, type Ref, type ShallowRef } from 'vue'
import { reducedMotion } from './reducedMotion'
import type { Size } from './useElementSize'

/** How long the dock takes to make room for an app or to close the gap of one that left. */
export const GLIDE_MS = 200
/** Sizes read in two ways can differ by a rounding at some scales. In CSS pixels. */
const SAME = 0.1

/**
 * Glides the items of the dock to their new places when `items` changes, and its sides to its new
 * width (`--dock-edge` on `frame`). The layout itself changes at once. Returns the size the window
 * has to show: the new one, but not before the sides have come in when the dock shrinks, or the
 * window would cut them.
 */
export function useDockGlide(
  frame: Readonly<Ref<HTMLElement | null>>,
  size: Readonly<Ref<Size | null>>,
  items: Readonly<Ref<unknown>>,
): Readonly<ShallowRef<Size | null>> {
  const shown = shallowRef<Size | null>(null)
  /** Where the layout last had each item, from the middle of the dock, which stays in the middle of
      whatever screen it is on. */
  const places = new WeakMap<Element, number>()
  let lastSize: Size | null = null
  let sides: Animation | undefined
  let comingIn = false

  watch(
    items,
    () => {
      // Another height is another monitor or another size in the settings, not an app that came or
      // went.
      const glides = keepsHeight() && !reducedMotion()
      // Read together, or the sides would be a frame ahead of the items.
      if (glides) {
        placeSides()
      }
      placeItems(glides)
    },
    { flush: 'post' },
  )

  watch(size, (now) => {
    if (!keepsHeight()) {
      stopSides()
    }
    lastSize = now
    placeItems(false)
    if (!comingIn) {
      shown.value = now
    }
  })

  function keepsHeight(): boolean {
    const now = frame.value?.getBoundingClientRect()
    return !!now && !!lastSize && Math.abs(now.height - lastSize.height) < SAME
  }

  function placeSides() {
    const element = frame.value
    const before = lastSize
    if (!element || !before) {
      return
    }
    const now = element.getBoundingClientRect()
    if (Math.abs(now.width - before.width) < SAME) {
      return
    }
    lastSize = { width: now.width, height: now.height }
    // How far inside its new sides the dock starts, or outside if negative.
    const current = parseFloat(getComputedStyle(element).getPropertyValue('--dock-edge')) || 0
    const edge = current + (now.width - before.width) / 2
    stopSides()
    comingIn = edge < 0
    sides = glide(element, '--dock-edge', edge)
    sides.onfinish = () => {
      comingIn = false
      shown.value = size.value
    }
  }

  function stopSides() {
    sides?.cancel()
    sides = undefined
    comingIn = false
  }

  function placeItems(glides: boolean) {
    const dock = frame.value?.querySelector('nav')
    if (!frame.value || !dock) {
      return
    }
    const start = dock.offsetLeft - frame.value.getBoundingClientRect().width / 2
    for (const item of dock.querySelectorAll<HTMLElement>(':scope > *')) {
      const before = places.get(item)
      if (isLeaving(item)) {
        // It fades out where it was, though the dock it is laid out in moves.
        item.style.left = `${(before ?? start) - start}px`
        continue
      }
      const now = start + item.offsetLeft
      places.set(item, now)
      if (glides && before !== undefined && Math.abs(before - now) >= SAME) {
        const current = parseFloat(getComputedStyle(item).translate) || 0
        glide(item, 'translate', before - now + current)
      }
    }
  }

  return shown
}

/** Marks what leaves the dock, which stays in the page while it fades out. */
export function markLeaving(item: Element): void {
  if (item instanceof HTMLElement) {
    item.dataset.leaving = ''
  }
}

export function isLeaving(item: HTMLElement): boolean {
  return item.dataset.leaving !== undefined
}

function glide(element: HTMLElement, property: string, from: number): Animation {
  return element.animate([{ [property]: `${from}px` }, { [property]: '0px' }], {
    duration: GLIDE_MS,
    easing: getComputedStyle(element).getPropertyValue('--motion-ease'),
  })
}
