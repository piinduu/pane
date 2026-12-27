<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch, type Component } from 'vue'
import type { Panel } from '@/bindings/Panel'
import { useAppearance } from '@/composables/useAppearance'
import { useBackdrop } from '@/composables/useBackdrop'
import { useGlass } from '@/composables/useGlass'
import { useMedia } from '@/composables/useMedia'
import { useNetwork } from '@/composables/useNetwork'
import { useRadios } from '@/composables/useRadios'
import { useRustValue } from '@/composables/useRustValue'
import { useVolume } from '@/composables/useVolume'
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

// Asked for with the page and before the panel, so that every panel has them in its first frame.
useGlass()
useBackdrop()
useMedia()
useNetwork()
useVolume()
useRadios()
useAppearance()
const panel = useRustValue<Panel | null>('flyout-panel-changed', 'flyout_panel', null)

// Only when the flyout is shown: a panel that takes the place of another one would blink.
const entering = ref(document.visibilityState === 'visible')

function enterWhenShown() {
  entering.value = document.visibilityState === 'visible'
}

watch(panel, (_, replaced) => {
  if (replaced) {
    entering.value = false
  }
})

function closeOnEscape(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    closeFlyout()
  }
}

onMounted(() => {
  window.addEventListener('keydown', closeOnEscape)
  document.addEventListener('visibilitychange', enterWhenShown)
})
onUnmounted(() => {
  window.removeEventListener('keydown', closeOnEscape)
  document.removeEventListener('visibilitychange', enterWhenShown)
})
</script>

<template>
  <component
    :is="PANELS[panel]"
    v-if="panel"
    :class="{ 'flyout-panel--entering': entering }"
    @animationend.self="entering = false"
  />
</template>
