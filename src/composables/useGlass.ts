import type { Ref } from 'vue'
import { useRustValue } from './useRustValue'

/**
 * Whether Windows lets Pane draw glass: off when "Transparency effects" is off or energy saver
 * is on. Starts as `false`, so a window never shows glass the user turned off.
 */
export function useGlass(): Ref<boolean> {
  return useRustValue('glass-changed', 'glass_allowed', false)
}
