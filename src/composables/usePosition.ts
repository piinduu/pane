import { computed, onScopeDispose, ref, watch, type Ref } from 'vue'
import type { NowPlaying } from '@/bindings/NowPlaying'

/**
 * Milliseconds into the track, moved forward on the page while it plays. It ticks when the shown
 * second changes, and only while the track plays and the page is visible.
 */
export function usePosition(media: Ref<NowPlaying | null>): Ref<number> {
  const now = ref(Date.now())
  let timer: ReturnType<typeof setTimeout> | undefined

  function positionAt(time: number): number {
    const timeline = media.value?.timeline
    if (!timeline) {
      return 0
    }
    const elapsed = media.value?.playing ? Math.max(0, time - timeline.at) * timeline.rate : 0
    return Math.min(timeline.position + elapsed, timeline.duration)
  }

  function schedule() {
    clearTimeout(timer)
    timer = undefined
    now.value = Date.now()

    const timeline = media.value?.timeline
    if (!media.value?.playing || !timeline || document.visibilityState !== 'visible') {
      return
    }
    const position = positionAt(now.value)
    if (position >= timeline.duration) {
      return
    }
    const untilNextSecond = (1000 - (position % 1000)) / timeline.rate
    timer = setTimeout(schedule, untilNextSecond)
  }

  watch(media, schedule, { immediate: true })
  document.addEventListener('visibilitychange', schedule)

  onScopeDispose(() => {
    clearTimeout(timer)
    document.removeEventListener('visibilitychange', schedule)
  })

  return computed(() => positionAt(now.value))
}
