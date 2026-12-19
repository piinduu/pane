import { computed, type ComputedRef } from 'vue'
import { useBackdrop } from '@/composables/useBackdrop'
import { useGlass } from '@/composables/useGlass'

export interface WallpaperGlass {
  /** For the panel's root, beside `flyout-panel`. */
  classes: ComputedRef<string[]>
  style: ComputedRef<Record<string, string>>
}

/**
 * The glass of a panel: the wallpaper under it, which Rust paints, so that it takes the tone of
 * the wallpaper as the bar above it does, rather than the Windows theme. Solid until it arrives,
 * or if glass is off.
 */
export function useWallpaperGlass(): WallpaperGlass {
  const backdrop = useBackdrop()
  const allowed = useGlass()
  const glass = computed(() => (allowed.value ? backdrop.value : null))
  return {
    classes: computed(() =>
      glass.value ? ['flyout-panel--glass', `flyout-panel--${glass.value.tone}`] : [],
    ),
    style: computed(() =>
      glass.value ? { '--backdrop': `url(${glass.value.url})` } : ({} as Record<string, string>),
    ),
  }
}
