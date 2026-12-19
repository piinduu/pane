<script setup lang="ts">
import VolumeControl from '@/components/VolumeControl.vue'
import { useVolume } from '@/composables/useVolume'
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
    <p v-if="volume.device" class="volume-flyout__device">{{ volume.device }}</p>
    <VolumeControl />
  </section>
</template>

<style scoped>
.volume-flyout {
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 10px;
  padding: 14px 16px;
}

.volume-flyout__device {
  margin: 0;
  overflow: hidden;
  font-size: 12px;
  opacity: var(--text-secondary-opacity);
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
