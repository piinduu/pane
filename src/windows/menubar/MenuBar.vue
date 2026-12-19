<script setup lang="ts">
import { computed } from 'vue'
import { useBackdrop } from '@/composables/useBackdrop'
import { useGlass } from '@/composables/useGlass'
import { closeFlyoutAndHiddenIcons } from '@/windows/flyout/control'
import BatteryWidget from './BatteryWidget.vue'
import HiddenIconsWidget from './HiddenIconsWidget.vue'
import MenuClock from './MenuClock.vue'
import NetworkWidget from './NetworkWidget.vue'
import NowPlayingWidget from './NowPlayingWidget.vue'
import ControlCenterWidget from './ControlCenterWidget.vue'
import VolumeWidget from './VolumeWidget.vue'

const backdrop = useBackdrop()
const glassAllowed = useGlass()
const glass = computed(() => (glassAllowed.value ? backdrop.value : null))
const style = computed(() => (glass.value ? { '--backdrop': `url(${glass.value.url})` } : {}))
</script>

<template>
  <header
    class="menubar"
    :class="glass ? ['menubar--glass', `menubar--${glass.tone}`] : []"
    :style="style"
    @pointerdown="closeFlyoutAndHiddenIcons"
  >
    <span class="menubar__title">Pane</span>
    <div class="menubar__status">
      <HiddenIconsWidget />
      <!-- Music before the icons: its width changes with the song, and the icons after it stay put. -->
      <NowPlayingWidget />
      <NetworkWidget />
      <VolumeWidget />
      <BatteryWidget />
      <ControlCenterWidget />
      <MenuClock />
    </div>
  </header>
</template>

<style scoped>
.menubar {
  position: relative;
  display: flex;
  align-items: center;
  gap: 16px;
  height: var(--menubar-height);
  padding: 0 12px;
  background: var(--glass-solid);
  border-bottom: 1px solid var(--glass-border);
}

/* The wallpaper behind the bar, already blurred by Rust, with the tint on top. The filter runs
   once on a still image. */
.menubar--glass {
  isolation: isolate;
  background: none;
}

.menubar--glass::before,
.menubar--glass::after {
  content: '';
  position: absolute;
  /* Down to the bottom border, which would otherwise show the sharp wallpaper. */
  inset: 0 0 -1px;
  z-index: -1;
}

.menubar--glass::before {
  background: var(--backdrop) center / 100% 100% no-repeat;
  filter: saturate(var(--glass-saturation));
}

/* On glass the colours follow the wallpaper behind the bar, not the Windows theme. */
.menubar--light {
  color: var(--glass-light-text);
}

.menubar--light::after {
  background: var(--glass-light-tint);
}

.menubar--dark {
  color: var(--glass-dark-text);
}

.menubar--dark::after {
  background: var(--glass-dark-tint);
}

.menubar__title {
  flex: none;
  font-weight: 600;
}

.menubar__status {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  margin-left: auto;
}
</style>
