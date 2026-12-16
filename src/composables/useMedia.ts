import { invoke } from '@tauri-apps/api/core'
import type { Ref } from 'vue'
import type { MediaAction } from '@/bindings/MediaAction'
import type { NowPlaying } from '@/bindings/NowPlaying'
import { useRustValue } from './useRustValue'

/** What is playing in the session Windows shows as current, or `null` when nothing is. */
export function useMedia(): Ref<NowPlaying | null> {
  return useRustValue<NowPlaying | null>('media-changed', 'now_playing', null)
}

/** Asks the app that is playing to act. The result arrives through `useMedia`. */
export function sendMediaAction(action: MediaAction): void {
  invoke('media_action', { action }).catch((error: unknown) => {
    console.error(`media action ${action.kind} could not be sent:`, error)
  })
}
