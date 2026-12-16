import { onScopeDispose, ref, type Ref } from 'vue'

const MINUTE = 60_000

/**
 * The current time, updated when each minute starts: one timer a minute instead of one a second.
 * It stops while the page is hidden and catches up as soon as it is shown again.
 */
export function useClock(): Ref<Date> {
  const now = ref(new Date())
  let timer: ReturnType<typeof setTimeout> | undefined

  function tick() {
    now.value = new Date()
    // Measured again on every tick, so a timer that fires early or late corrects itself.
    timer = setTimeout(tick, MINUTE - (now.value.getTime() % MINUTE))
  }

  function stop() {
    clearTimeout(timer)
    timer = undefined
  }

  function onVisibilityChange() {
    stop()
    if (document.visibilityState === 'visible') {
      tick()
    }
  }

  document.addEventListener('visibilitychange', onVisibilityChange)
  onVisibilityChange()

  onScopeDispose(() => {
    stop()
    document.removeEventListener('visibilitychange', onVisibilityChange)
  })

  return now
}
