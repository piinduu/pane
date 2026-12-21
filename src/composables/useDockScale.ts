import { onScopeDispose, watchEffect } from 'vue'
import { useRustValue } from './useRustValue'

/**
 * Draws the dock at the size Rust picks for the monitor it is on: the dock tokens in
 * `src/theme/tokens.css` multiply by `--dock-scale`, which has to be set on the root for them to
 * see it.
 */
export function useDockScale(): void {
  const scale = useRustValue('dock-scale-changed', 'dock_scale', 1)
  const root = document.documentElement.style

  watchEffect(() => {
    if (Number.isFinite(scale.value) && scale.value > 0) {
      root.setProperty('--dock-scale', String(scale.value))
    }
  })
  onScopeDispose(() => root.removeProperty('--dock-scale'))
}
