import type { Ref } from 'vue'
import type { BarInk } from '@/bindings/BarInk'
import { useRustValue } from './useRustValue'

/**
 * The text colour that each end of this menu bar needs on the wallpaper behind it, or `null`
 * until Rust has read it. It follows changes of wallpaper, monitor, scale and bar position.
 */
export function useBarInk(): Ref<BarInk | null> {
  return useRustValue<BarInk | null>('bar-ink-changed', 'bar_ink', null)
}
