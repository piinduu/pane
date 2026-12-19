import type { Ref } from 'vue'
import type { Battery } from '@/bindings/Battery'
import { useRustValue } from './useRustValue'

/** Where Windows turns battery saver on by default. */
const LOW_BATTERY = 20

/** The battery the menu bar shows, or `null` on a machine without one. */
export function useBattery(): Ref<Battery | null> {
  return useRustValue<Battery | null>('battery-changed', 'battery', null)
}

export function isLow(battery: Battery): boolean {
  return battery.percent <= LOW_BATTERY && !battery.plugged
}

export function batteryLabel(battery: Battery): string {
  const state = battery.charging ? 'charging' : battery.plugged ? 'plugged in' : null
  return [`Battery ${battery.percent}%`, state].filter((part) => part !== null).join(', ')
}
