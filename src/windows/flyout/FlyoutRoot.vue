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
import { closeFlyout, onFlyoutClosed, onFlyoutOpened, onPanelShown } from './control'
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

const state = ref<'entering' | 'open' | 'closed'>('entering')

function onOpened() {
  if (state.value === 'closed') {
    state.value = 'entering'
  }
}

// Also when another panel takes the place of one that was still entering: it would blink.
function onEntered() {
  if (state.value === 'entering') {
    state.value = 'open'
  }
}

function onClosed() {
  state.value = 'closed'
}

function closeOnEscape(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    closeFlyout()
  }
}

let stops: (() => void)[] = []
onMounted(() => {
  window.addEventListener('keydown', closeOnEscape)
  stops = [onPanelShown(onEntered), onFlyoutOpened(onOpened), onFlyoutClosed(onClosed)]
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
    :class="`flyout-panel--${state}`"
    @animationend.self="onEntered"
  />
</template>
