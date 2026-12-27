import { invoke } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { shallowRef, type Ref } from 'vue'

const values = new Map<string, Ref<unknown>>()

/**
 * A value owned by Rust: read once with `command`, then kept up to date by `event`.
 * Holds `initial` until the first answer arrives. The whole page shares it for as long as the page
 * lives, so a component that comes later has the value in its first frame.
 */
export function useRustValue<T>(event: string, command: string, initial: T): Ref<T> {
  const known = values.get(command)
  if (known) {
    return known as Ref<T>
  }
  const value = shallowRef(initial) as Ref<T>
  values.set(command, value)
  follow(event, command, value).catch((error: unknown) => {
    values.delete(command)
    console.error(`${command} could not be read:`, error)
  })
  return value
}

async function follow<T>(event: string, command: string, value: Ref<T>): Promise<void> {
  let received = false
  // Listen first, so a change sent while the current value is on its way is not lost.
  await getCurrentWebviewWindow().listen<T>(event, (message) => {
    received = true
    value.value = message.payload
  })
  const current = await invoke<T>(command)
  // An event that arrived meanwhile is at least as new.
  if (!received) {
    value.value = current
  }
}
