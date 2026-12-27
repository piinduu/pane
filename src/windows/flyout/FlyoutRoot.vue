<script setup lang="ts">
import { onMounted, onUnmounted, ref, type Component } from 'vue'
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
import { closeFlyout, onFlyoutClosed, onPanelShown } from './control'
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

const closed = ref(false)
const entering = ref(true)

// A panel that takes the place of another one does not enter: it would blink.
function show() {
  entering.value = closed.value
  closed.value = false
}

function clear() {
  entering.value = false
  closed.value = true
}

function closeOnEscape(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    closeFlyout()
  }
}

let stops: (() => void)[] = []
onMounted(() => {
  window.addEventListener('keydown', closeOnEscape)
  stops = [onPanelShown(show), onFlyoutClosed(clear)]
})
onUnmounted(() => {
  window.removeEventListener('keydown', closeOnEscape)
  stops.forEach((stop) => stop())
})
</script>

<template>
  <component
    :is="PANELS[panel]"
    v-if="panel"
    :class="{ 'flyout-panel--entering': entering, 'flyout-panel--closed': closed }"
    @animationend.self="entering = false"
  />
</template>
