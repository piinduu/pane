import { invoke } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { onScopeDispose, ref, type Ref } from 'vue'

/**
 * A value owned by Rust: read once with `command`, then kept up to date by `event`.
 * Holds `initial` until the first answer arrives.
 */
export function useRustValue<T>(event: string, command: string, initial: T): Ref<T> {
  const value = ref(initial) as Ref<T>
  let received = false
  let unlisten: (() => void) | undefined
  let disposed = false

  // Listen first, so a change sent while the current value is on its way is not lost.
  void getCurrentWebviewWindow()
    .listen<T>(event, (message) => {
      received = true
      value.value = message.payload
    })
    .then(async (stop) => {
      if (disposed) {
        stop()
        return
      }
      unlisten = stop
      const current = await invoke<T>(command)
      // An event that arrived meanwhile is at least as new.
      if (!received && !disposed) {
        value.value = current
      }
    })
    .catch((error: unknown) => {
      console.error(`${command} could not be read:`, error)
    })

  onScopeDispose(() => {
    disposed = true
    unlisten?.()
  })

  return value
}
