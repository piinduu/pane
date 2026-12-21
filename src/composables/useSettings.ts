import type { Ref } from 'vue'
import type { PageSettings } from '@/bindings/PageSettings'
import { useRustValue } from './useRustValue'

/** What the user chose in `config.toml` that a page draws, or `null` until Rust has answered. */
export function useSettings(): Ref<PageSettings | null> {
  return useRustValue<PageSettings | null>('settings-changed', 'settings', null)
}
