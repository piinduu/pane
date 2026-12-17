import { invoke } from '@tauri-apps/api/core'
import type { Ref } from 'vue'
import type { DockApp } from '@/bindings/DockApp'
import { useRustValue } from './useRustValue'

/**
 * The apps in the dock, or `null` until Rust has read them: the pinned ones in the order of the
 * settings file, then the other running apps in the order they opened. It follows every save of
 * the file, every app window that opens or closes and every change of the dock's scale.
 */
export function useDockApps(): Ref<DockApp[] | null> {
  return useRustValue<DockApp[] | null>('dock-apps-changed', 'dock_apps', null)
}

/** What a click does: launch the app, bring it to the front, minimize it or go to its next window. */
export function activateApp(id: string): void {
  invoke('activate_app', { id }).catch((error: unknown) => {
    console.error(`${id} could not be activated:`, error)
  })
}

/** Launches the app again, even if it is running. */
export function launchApp(id: string): void {
  invoke('launch_app', { id }).catch((error: unknown) => {
    console.error(`${id} could not be launched:`, error)
  })
}
