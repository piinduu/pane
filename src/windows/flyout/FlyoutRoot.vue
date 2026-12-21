<script setup lang="ts">
import { onMounted, onUnmounted, type Component } from 'vue'
import type { Panel } from '@/bindings/Panel'
import { useRustValue } from '@/composables/useRustValue'
import ControlCenterFlyout from './ControlCenterFlyout.vue'
import { closeFlyout } from './control'
import MediaFlyout from './MediaFlyout.vue'
import NetworkFlyout from './NetworkFlyout.vue'
import PaneFlyout from './PaneFlyout.vue'
import VolumeFlyout from './VolumeFlyout.vue'

// A `Record` over `Panel` makes a panel added in Rust fail the typecheck until it has a page.
const PANELS: Record<Panel, Component> = {
  media: MediaFlyout,
  network: NetworkFlyout,
  volume: VolumeFlyout,
  controlCenter: ControlCenterFlyout,
  pane: PaneFlyout,
}

const panel = useRustValue<Panel | null>('flyout-panel-changed', 'flyout_panel', null)

function closeOnEscape(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    closeFlyout()
  }
}

onMounted(() => window.addEventListener('keydown', closeOnEscape))
onUnmounted(() => window.removeEventListener('keydown', closeOnEscape))
</script>

<template>
  <component :is="PANELS[panel]" v-if="panel" />
</template>
