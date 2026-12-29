import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { onScopeDispose, ref, type Ref } from 'vue'

/**
 * Whether the bar is to be seen. Rust hides its window for a fullscreen app a moment after saying it
 * is not, so that the page can fade out first, and shows it before saying it is again.
 */
export function useInSight(): Readonly<Ref<boolean>> {
  const inSight = ref(true)
  const stop = getCurrentWebviewWindow().listen<boolean>('in-sight-changed', ({ payload }) => {
    inSight.value = payload
  })
  stop.catch((error: unknown) => {
    console.error('the bar cannot fade around fullscreen apps:', error)
  })
  onScopeDispose(() => void stop.then((unlisten) => unlisten()).catch(() => {}))

  return inSight
}
