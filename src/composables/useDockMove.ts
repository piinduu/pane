import { invoke } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { nextTick, onScopeDispose, ref, type Ref } from 'vue'

/**
 * Whether the dock is on its way to another monitor. Rust conceals its window meanwhile, and shows it
 * once the page says it has laid the dock out at the size of that monitor.
 */
export function useDockMove(onMove: () => void): Readonly<Ref<boolean>> {
  const moving = ref(false)
  let latest = 0

  const stop = getCurrentWebviewWindow().listen<number>('dock-moved', async ({ payload: run }) => {
    latest = run
    moving.value = true
    onMove()
    await nextTick()
    // The size observer reports the new size at the end of the first frame, and Rust has to fit the
    // window to it before showing it.
    await frame()
    await frame()
    if (run !== latest) {
      return
    }
    await invoke('dock_arrived', { run }).catch((error: unknown) => {
      console.error('the dock could not come into sight:', error)
    })
    if (run === latest) {
      moving.value = false
    }
  })
  stop.catch((error: unknown) => {
    console.error('the moves of the dock cannot be followed:', error)
  })
  onScopeDispose(() => void stop.then((unlisten) => unlisten()).catch(() => {}))

  return moving
}

function frame(): Promise<unknown> {
  return new Promise((resolve) => requestAnimationFrame(resolve))
}
