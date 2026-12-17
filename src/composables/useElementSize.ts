import { onScopeDispose, shallowRef, watch, type Ref, type ShallowRef } from 'vue'

export interface Size {
  width: number
  height: number
}

/**
 * Border-box size of `target` in CSS pixels, or `null` while it is not in the page. Updated by a
 * ResizeObserver, so only when the size really changes.
 */
export function useElementSize(
  target: Readonly<Ref<HTMLElement | null>>,
): Readonly<ShallowRef<Size | null>> {
  const size = shallowRef<Size | null>(null)
  let observer: ResizeObserver | undefined

  watch(
    target,
    (element) => {
      observer?.disconnect()
      observer = undefined
      size.value = null
      if (!element) {
        return
      }
      observer = new ResizeObserver(([entry]) => {
        const box = entry?.borderBoxSize[0]
        if (box) {
          size.value = { width: box.inlineSize, height: box.blockSize }
        }
      })
      observer.observe(element)
    },
    { immediate: true, flush: 'post' },
  )

  onScopeDispose(() => observer?.disconnect())

  return size
}
