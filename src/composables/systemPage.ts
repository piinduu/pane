import { invoke } from '@tauri-apps/api/core'
import type { SystemPage } from '@/bindings/SystemPage'

/**
 * Opens a Windows page for what Pane does not do itself. Call it from the click that asked for
 * it: Rust lets the page come to the front only while Pane still has that input. From the flyout,
 * that means before closing it.
 */
export function openSystemPage(page: SystemPage): void {
  invoke('open_system_page', { page }).catch((error: unknown) => {
    console.error(`${page} could not be opened:`, error)
  })
}
