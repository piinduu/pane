import { computed, type ComputedRef } from 'vue'
import { useRustValue } from './useRustValue'
import { useSettings } from './useSettings'

/**
 * Whether a window draws glass: Windows lets it (off when "Transparency effects" is off or energy
 * saver is on) and the user has not turned it off in `config.toml`. Starts as `false`, so a window
 * never shows glass that was turned off.
 */
export function useGlass(): ComputedRef<boolean> {
  const windows = useRustValue('glass-changed', 'glass_allowed', false)
  const settings = useSettings()
  return computed(() => windows.value && settings.value?.glass === true)
}
