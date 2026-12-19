<script setup lang="ts">
import { computed, useTemplateRef, watch } from 'vue'
import VolumeIcon from '@/components/VolumeIcon.vue'
import { setVolume, useVolume } from '@/composables/useVolume'
import { toggleFlyout } from '@/windows/flyout/control'
import { VolumeWheel } from './wheel'

const volume = useVolume()
const root = useTemplateRef('root')
const wheel = new VolumeWheel()

const label = computed(() => {
  if (!volume.value) {
    return ''
  }
  return volume.value.muted ? 'Volume, muted' : `Volume ${volume.value.level}%`
})

watch(volume, (reported) => {
  if (reported) {
    wheel.report(reported.level)
  }
})

// The bar never takes focus, so this only reaches it while Windows' "Scroll inactive windows
// when I hover over them" is on, as it is by default.
function turn(event: WheelEvent) {
  if (!volume.value) {
    return
  }
  const level = wheel.turn(event, volume.value.level, event.timeStamp, window.devicePixelRatio)
  if (level !== null) {
    setVolume(level)
  }
}
</script>

<template>
  <!-- A press here must not reach the bar, which closes the flyout on any other press. -->
  <button
    v-if="volume"
    ref="root"
    class="bar-button bar-button--icon"
    :aria-label="label"
    @pointerdown.stop
    @click="toggleFlyout('volume', root)"
    @wheel.passive="turn"
  >
    <VolumeIcon :level="volume.level" :muted="volume.muted" />
  </button>
</template>
