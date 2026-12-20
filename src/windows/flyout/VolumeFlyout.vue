<script setup lang="ts">
import VolumeControl from '@/components/VolumeControl.vue'
import { useVolume } from '@/composables/useVolume'
import AudioOutputs from './AudioOutputs.vue'
import { useWallpaperGlass } from './useWallpaperGlass'

const volume = useVolume()
const glass = useWallpaperGlass()
</script>

<template>
  <section
    v-if="volume"
    class="volume-flyout flyout-panel"
    :class="glass.classes.value"
    :style="glass.style.value"
    aria-label="Volume"
  >
    <AudioOutputs panel="volume">
      <VolumeControl />
    </AudioOutputs>
  </section>
</template>

<style scoped>
.volume-flyout {
  display: flex;
  flex-direction: column;
  justify-content: center;
  padding: 14px 16px;
}
</style>
