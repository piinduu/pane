import { invoke } from '@tauri-apps/api/core'
import type { Ref } from 'vue'
import type { Appearance } from '@/bindings/Appearance'
import { useRustValue } from './useRustValue'

/** Dark or light mode and the accent colours, or `null` until Rust has read them. */
export function useAppearance(): Ref<Appearance | null> {
  return useRustValue<Appearance | null>('appearance-changed', 'appearance', null)
}

/** Switches apps and Windows to dark or light mode. */
export function setDarkMode(dark: boolean): void {
  invoke('set_dark_mode', { dark }).catch((error: unknown) => {
    console.error('the dark mode could not be switched:', error)
  })
}
