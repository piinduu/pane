<script setup lang="ts">
import { computed, type Component } from 'vue'
import type { Ink } from '@/bindings/Ink'
import type { Widget } from '@/bindings/Widget'
import { useBarInk } from '@/composables/useBarInk'
import { useGlass } from '@/composables/useGlass'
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
    :class="{ 'menubar--clear': ink }"
    @pointerdown="closeFlyoutAndHiddenIcons"
  >
    <PaneMenuButton :class="inkClasses(ink?.left)" />
    <div class="menubar__status" :class="inkClasses(ink?.right)">
      <component :is="WIDGETS[widget]" v-for="widget in widgets" :key="widget" />
      <MenuClock />
    </div>
    <template v-if="ink">
      <div class="shade shade--left" :class="inkClasses(ink.left)" />
      <div class="shade shade--right" :class="inkClasses(ink.right)" />
    </template>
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

.menubar--clear {
  isolation: isolate;
  background: none;
  border-bottom-color: transparent;
}

/* The colours follow the wallpaper behind each end of the bar, not the Windows theme. */
.ink--light {
  --shade: var(--bar-light-shade);
  --shadow: var(--bar-light-shadow);
  color: var(--glass-light-text);
}

.ink--dark {
  --shade: var(--bar-dark-shade);
  --shadow: var(--bar-dark-shadow);
  color: var(--glass-dark-text);
}

.ink--dark.ink--weak {
  --shade: var(--bar-dark-shade-weak);
}

.ink--weak:not(.shade) {
  filter: var(--shadow);
}

.shade {
  position: absolute;
  inset: 0 0 -1px;
  z-index: -1;
  background: var(--shade);
  pointer-events: none;
}

/* Each end has its own shade, and they cross over where the bar has no text. */
.shade--left {
  mask-image: linear-gradient(
    to right,
    #000 var(--bar-ink-left),
    transparent calc(100% - var(--bar-ink-right))
  );
}

.shade--right {
  mask-image: linear-gradient(
    to left,
    #000 var(--bar-ink-right),
    transparent calc(100% - var(--bar-ink-left))
  );
}

.menubar__status {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  margin-left: auto;
}
</style>
