import { invoke } from '@tauri-apps/api/core'
import type { Panel } from '@/bindings/Panel'

/**
 * Opens `panel` in the flyout under `widget`, or closes it if it is already open there. The
 * widget must stop `pointerdown`: the menu bar closes the flyout on any press that reaches it,
 * and the click would then open it again instead of switching panels.
 */
export function toggleFlyout(panel: Panel, widget: Element | null): void {
  if (!widget) {
    return
  }
  const { left, right } = widget.getBoundingClientRect()
  invoke('toggle_flyout', { panel, left, right }).catch((error: unknown) => {
    console.error(`the ${panel} flyout could not be opened:`, error)
  })
}

/**
 * Closes the flyout. The menu bar and the dock call it on any press, because they never take
 * focus and so the flyout does not lose it when they are clicked.
 */
export function closeFlyout(): void {
  invoke('close_flyout').catch((error: unknown) => {
    console.error('the flyout could not be closed:', error)
  })
}
