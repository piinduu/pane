import type { Ref } from 'vue'
import type { BackdropImage } from '@/bindings/BackdropImage'
import { useRustValue } from './useRustValue'

/**
 * The blurred wallpaper behind this window and whether it is light or dark, or `null` until
 * Rust has painted it. It follows changes of wallpaper, monitor, scale and bar position.
 */
export function useBackdrop(): Ref<BackdropImage | null> {
  return useRustValue<BackdropImage | null>('backdrop-changed', 'backdrop', null)
}
