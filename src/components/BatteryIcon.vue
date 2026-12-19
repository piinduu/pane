<script setup lang="ts">
import { computed, useId } from 'vue'
import type { Battery } from '@/bindings/Battery'
import { isLow } from '@/composables/useBattery'

const props = defineProps<{ battery: Battery }>()

const FILL_WIDTH = 13
const BOLT = 'M12.8 5.5 7.8 12.6h3.2l-1.4 5.9 5-7.3h-3.2z'

// Each icon on the page needs its own mask, or every icon would use the first one's.
const mask = useId()
const width = computed(() => (FILL_WIDTH * props.battery.percent) / 100)
const state = computed(() =>
  props.battery.charging ? 'charging' : isLow(props.battery) ? 'low' : 'normal',
)
</script>

<template>
  <svg class="battery-icon" viewBox="0 0 24 24" aria-hidden="true" :data-state="state">
    <!-- The bolt cuts a gap out of the charge, so it can be told apart from it. -->
    <mask :id="mask">
      <rect width="24" height="24" fill="white" />
      <path v-if="state === 'charging'" :d="BOLT" stroke="black" stroke-width="2.5" />
    </mask>
    <rect
      x="2.5"
      y="7"
      width="17"
      height="10"
      rx="2.5"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      :mask="`url(#${mask})`"
    />
    <rect x="20.5" y="10" width="1.5" height="4" rx="0.75" fill="currentColor" />
    <rect
      class="battery-icon__charge"
      x="4.5"
      y="9"
      :width="width"
      height="6"
      rx="1"
      :mask="`url(#${mask})`"
    />
    <path v-if="state === 'charging'" :d="BOLT" fill="currentColor" />
  </svg>
</template>

<style scoped>
.battery-icon {
  display: block;
  width: 1em;
  height: 1em;
}

.battery-icon__charge {
  fill: currentColor;
}

[data-state='low'] .battery-icon__charge {
  fill: var(--battery-low);
}
</style>
