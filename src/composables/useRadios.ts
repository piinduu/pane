import { invoke } from '@tauri-apps/api/core'
import type { Ref } from 'vue'
import type { RadioKind } from '@/bindings/RadioKind'
import type { Radios } from '@/bindings/Radios'
import { useRustValue } from './useRustValue'

/** The Wi-Fi and Bluetooth radios, each `null` on a machine without it. */
export function useRadios(): Ref<Radios> {
  return useRustValue<Radios>('radios-changed', 'radios', { wifi: null, bluetooth: null })
}

/** Turns a radio on or off. The new state comes back as a report once Windows has made it. */
export function setRadio(kind: RadioKind, on: boolean): void {
  invoke('set_radio', { kind, on }).catch((error: unknown) => {
    console.error(`the ${kind} radio could not be switched:`, error)
  })
}
