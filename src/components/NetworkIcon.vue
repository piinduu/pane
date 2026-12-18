<script setup lang="ts">
import { computed } from 'vue'
import type { Network } from '@/bindings/Network'

const props = defineProps<{ network: Network | null }>()

// On a 24 grid, every icon centred on x = 11 and clear of x > 19, where the mark of a connection
// that does not reach the internet goes. Without the mark the icon moves to the centre.
const WIFI = [
  'M11 17.5h.01',
  'M8.53 15.03a3.5 3.5 0 0 1 4.94 0',
  'M6.05 12.55a7 7 0 0 1 9.9 0',
  'M3.58 10.08a10.5 10.5 0 0 1 14.84 0',
]
const CELLULAR = ['M5 19v-3', 'M9 19v-6', 'M13 19v-9', 'M17 19v-12']
const ETHERNET =
  'M5 5h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM8 19h6M11 15v4'
// Three linked boxes: a connection that is not a piece of hardware, mostly a VPN.
const OTHER = 'M8.5 3h5v5h-5zM4 15h4.5v4.5H4zM13.5 15H18v4.5h-4.5zM11 8v3.5M6.25 15v-1.5h9.5V15'
// A crossed globe, as Windows draws having no connection.
const NONE =
  'M18 12a7 7 0 1 1-14 0a7 7 0 1 1 14 0zM4 12h14M11 5c2.6 2.6 2.6 11.4 0 14M11 5c-2.6 2.6-2.6 11.4 0 14M4 4l14 16'
const NO_INTERNET = 'M21 14v3M21 20h.01'

/** The parts of a signal icon split into lit and dim, from Windows' bars (0 to 5). */
function bars(parts: string[], signal: number | null, alwaysLit = 0) {
  const shown = parts.length - alwaysLit
  const count = alwaysLit + (signal === null ? shown : Math.round((signal / 5) * shown))
  return { lit: parts.slice(0, count).join(''), dim: parts.slice(count).join('') }
}

const icon = computed(() => {
  const network = props.network
  if (!network) {
    return { kind: 'none', lit: NONE, dim: '', mark: false }
  }
  const mark = network.reach !== 'internet'
  switch (network.kind) {
    case 'wifi':
      // The dot is always lit, so a weak signal still reads as Wi-Fi.
      return { kind: 'wifi', ...bars(WIFI, network.signal, 1), mark }
    case 'cellular':
      return { kind: 'cellular', ...bars(CELLULAR, network.signal), mark }
    case 'ethernet':
      return { kind: 'ethernet', lit: ETHERNET, dim: '', mark }
    default:
      return { kind: 'other', lit: OTHER, dim: '', mark }
  }
})
</script>

<template>
  <svg
    class="network-icon"
    viewBox="0 0 24 24"
    aria-hidden="true"
    fill="none"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
    :data-kind="icon.kind"
  >
    <g :transform="icon.mark ? undefined : 'translate(1 0)'">
      <path v-if="icon.dim" class="network-icon__dim" :d="icon.dim" />
      <path :d="icon.lit" />
    </g>
    <path v-if="icon.mark" class="network-icon__mark" :d="NO_INTERNET" />
  </svg>
</template>

<style scoped>
.network-icon {
  display: block;
  width: 1em;
  height: 1em;
}

.network-icon__dim {
  opacity: 0.35;
}
</style>
