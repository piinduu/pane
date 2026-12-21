import { invoke } from '@tauri-apps/api/core'
import type { PowerAction } from '@/bindings/PowerAction'

/**
 * Locks, sleeps, restarts, shuts down or signs out. Rust only takes it from the Pane menu while
 * it is open, and closes the flyout first.
 */
export function powerAction(action: PowerAction): void {
  invoke('power_action', { action }).catch((error: unknown) => {
    console.error(`${action} could not be done:`, error)
  })
}

export function quitPane(): void {
  invoke('quit_pane').catch((error: unknown) => {
    console.error('Pane could not quit:', error)
  })
}
