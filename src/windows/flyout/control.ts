import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Panel } from '@/bindings/Panel'
import type { SystemPage } from '@/bindings/SystemPage'
import { openSystemPage } from '@/composables/systemPage'

/**
 * Opens `panel` in the flyout under `widget`, or closes it if it is already open there. The
 * widget must stop `pointerdown`: the menu bar closes the flyout on any press that reaches it,
 * and the click would then open it again instead of switching panels.
 */
export function toggleFlyout(panel: Panel, widget: Element | null): void {
  toggleUnder(widget, 'toggle_flyout', { panel }, `the ${panel} flyout could not be opened:`)
}

/** Opens the taskbar's hidden icons under `widget`, or closes them. Same rule for `pointerdown`. */
export function toggleHiddenIcons(widget: Element | null): void {
  toggleUnder(widget, 'toggle_hidden_icons', {}, 'the hidden icons could not be opened:')
}

function toggleUnder(
  widget: Element | null,
  command: string,
  args: Record<string, unknown>,
  failure: string,
): void {
  if (!widget) {
    return
  }
  const { left, right } = widget.getBoundingClientRect()
  invoke(command, { ...args, left, right }).catch((error: unknown) => {
    console.error(failure, error)
  })
}

export function closeFlyout(): void {
  invoke('close_flyout').catch((error: unknown) => {
    console.error('the flyout could not be closed:', error)
  })
}

export function growFlyout(panel: Panel, by: number): void {
  invoke('grow_flyout', { panel, by }).catch((error: unknown) => {
    console.error(`the ${panel} flyout could not grow:`, error)
  })
}

/** Calls `callback` whenever Rust shows a panel, the same one again included. Returns the stop. */
export function onPanelShown(callback: () => void): () => void {
  return on('flyout-panel-changed', callback)
}

export function onFlyoutOpened(callback: () => void): () => void {
  return on('flyout-opened', callback)
}

export function onFlyoutClosed(callback: () => void): () => void {
  return on('flyout-closed', callback)
}

function on(event: string, callback: () => void): () => void {
  const stop = listen(event, callback)
  return () => void stop.then((unlisten) => unlisten())
}

/**
 * Closes the flyout and the taskbar's hidden icons. The menu bar and the dock call it on any press:
 * a click on them does not always take the focus from either, so their losing the focus cannot be
 * counted on.
 */
export function closeFlyoutAndHiddenIcons(): void {
  invoke('close_flyout_and_hidden_icons').catch((error: unknown) => {
    console.error('the flyout and the hidden icons could not be closed:', error)
  })
}

/** Opens `page` from a panel and closes the flyout, in this order: the page may only come to the
 * front while the flyout has the focus. */
export function openFromFlyout(page: SystemPage): void {
  openSystemPage(page)
  closeFlyout()
}
