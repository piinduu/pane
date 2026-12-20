import { invoke } from '@tauri-apps/api/core'
import type { Ref } from 'vue'
import type { Volume } from '@/bindings/Volume'
import { useRustValue } from './useRustValue'

/** The volume of the default output device, or `null` while there is none. */
export function useVolume(): Ref<Volume | null> {
  return useRustValue<Volume | null>('volume-changed', 'volume', null)
}

/** Sets the volume in percent. A level above zero also turns mute off. */
export function setVolume(level: number): void {
  invoke('set_volume', { level: Math.round(Math.min(Math.max(level, 0), 100)) }).catch(
    (error: unknown) => {
      console.error('the volume could not be set:', error)
    },
  )
}

/** Makes the output device with this id the default for everything. */
export function setAudioOutput(id: string): void {
  invoke('set_audio_output', { id }).catch((error: unknown) => {
    console.error('the output device could not be changed:', error)
  })
}

export function setMuted(muted: boolean): void {
  invoke('set_muted', { muted }).catch((error: unknown) => {
    console.error('the volume could not be muted:', error)
  })
}
