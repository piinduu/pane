import { invoke } from '@tauri-apps/api/core'
import type { Ref } from 'vue'
import type { DockApp } from '@/bindings/DockApp'
import { useRustValue } from './useRustValue'

/**
 * The apps pinned in the settings file, in order, or `null` until Rust has read them. It follows
 * every save of the file and every change of the dock's scale.
 */
export function useDockApps(): Ref<DockApp[] | null> {
  return useRustValue<DockApp[] | null>('dock-apps-changed', 'dock_apps', null)
}

export function launchApp(id: string): void {
  invoke('launch_app', { id }).catch((error: unknown) => {
    console.error(`${id} could not be launched:`, error)
  })
}
