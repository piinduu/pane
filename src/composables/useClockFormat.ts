import { invoke } from '@tauri-apps/api/core'
import { ref, type Ref } from 'vue'
import type { ClockFormat } from '@/bindings/ClockFormat'

/** The user's regional time format, or `null` until Rust answers. Read once per page. */
export function useClockFormat(): Ref<ClockFormat | null> {
  const format = ref<ClockFormat | null>(null)
  invoke<ClockFormat>('clock_format')
    .then((value) => {
      format.value = value
    })
    .catch((error: unknown) => {
      console.error('clock_format could not be read:', error)
    })
  return format
}
