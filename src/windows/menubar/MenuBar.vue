<script setup lang="ts">
import { computed, type Component } from 'vue'
import type { Ink } from '@/bindings/Ink'
import type { Widget } from '@/bindings/Widget'
import { useBarInk } from '@/composables/useBarInk'
import { useGlass } from '@/composables/useGlass'
import { useInSight } from '@/composables/useInSight'
import { useSettings } from '@/composables/useSettings'
import { closeFlyoutAndHiddenIcons } from '@/windows/flyout/control'
import BatteryWidget from './BatteryWidget.vue'
import HiddenIconsWidget from './HiddenIconsWidget.vue'
import MenuClock from './MenuClock.vue'
import NetworkWidget from './NetworkWidget.vue'
import NowPlayingWidget from './NowPlayingWidget.vue'
import PaneMenuButton from './PaneMenuButton.vue'
import ControlCenterWidget from './ControlCenterWidget.vue'
import VolumeWidget from './VolumeWidget.vue'

const WIDGETS: Record<Widget, Component> = {
  'hidden-icons': HiddenIconsWidget,
  music: NowPlayingWidget,
  network: NetworkWidget,
  volume: VolumeWidget,
  battery: BatteryWidget,
  'control-center': ControlCenterWidget,
}

const settings = useSettings()
const widgets = computed(() => settings.value?.widgets ?? [])
const barInk = useBarInk()
const inSight = useInSight()
const glassAllowed = useGlass()
// Without it the bar is solid: text of the wrong colour on the bare wallpaper could not be read.
const ink = computed(() => (glassAllowed.value ? barInk.value : null))

function inkClasses(end?: Ink) {
  return end ? ['ink', `ink--${end.tone}`, { 'ink--weak': end.weak }] : []
}
</script>

<template>
  <header
    class="menubar"
    :class="{ 'menubar--clear': ink, 'menubar--away': !inSight }"
    @pointerdown="closeFlyoutAndHiddenIcons"
  >
    <PaneMenuButton :class="inkClasses(ink?.left)" />
    <div class="menubar__status" :class="inkClasses(ink?.right)">
      <component :is="WIDGETS[widget]" v-for="widget in widgets" :key="widget" />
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
  transition: opacity var(--bar-fade);
}

.menubar--away {
  opacity: 0;
}

.menubar--clear {
  background: none;
  border-bottom-color: transparent;
}

/* The colours follow the wallpaper behind each end of the bar, not the Windows theme. */
.ink--light {
  --shadow: var(--bar-light-shadow);
  color: var(--glass-light-text);
}

.ink--dark {
  --shadow: var(--bar-dark-shadow);
  color: var(--glass-dark-text);
}

.ink--weak {
  filter: var(--shadow);
}

.menubar__status {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  margin-left: auto;
}
</style>
