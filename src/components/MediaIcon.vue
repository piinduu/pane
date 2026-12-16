<script setup lang="ts">
import { computed } from 'vue'

export type MediaIconName =
  'play' | 'pause' | 'previous' | 'next' | 'shuffle' | 'repeat' | 'repeat-one' | 'note'

const props = defineProps<{ name: MediaIconName }>()

// Filled shapes for the transport buttons, strokes for the toggles, on a 24 px grid.
const icons: Record<MediaIconName, { d: string; stroke?: boolean }> = {
  play: { d: 'M8 5.5v13a1 1 0 0 0 1.5.86l10.5-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z' },
  pause: {
    d:
      'M6.5 5.5a1 1 0 0 1 1-1H10a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H7.5a1 1 0 0 1-1-1z' +
      'M13 5.5a1 1 0 0 1 1-1h2.5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H14a1 1 0 0 1-1-1z',
  },
  previous: {
    d:
      'M19.5 6.2v11.6a1 1 0 0 1-1.55.83l-8.7-5.8a1 1 0 0 1 0-1.66l8.7-5.8a1 1 0 0 1 1.55.83z' +
      'M7 5.5a1 1 0 0 0-1-1h-.5a1 1 0 0 0-1 1v13a1 1 0 0 0 1 1H6a1 1 0 0 0 1-1z',
  },
  next: {
    d:
      'M4.5 6.2v11.6a1 1 0 0 0 1.55.83l8.7-5.8a1 1 0 0 0 0-1.66l-8.7-5.8a1 1 0 0 0-1.55.83z' +
      'M17 5.5a1 1 0 0 1 1-1h.5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H18a1 1 0 0 1-1-1z',
  },
  shuffle: {
    d:
      'M3 7h3.5c3.5 0 5.5 10 10 10H21M18 14l3 3-3 3' +
      'M3 17h3.5c1.3 0 2.4-.8 3.3-2M13.2 9c.9-1.2 2-2 3.3-2H21M18 4l3 3-3 3',
    stroke: true,
  },
  repeat: {
    d: 'M4 12V9.5A2.5 2.5 0 0 1 6.5 7H20M17 4l3 3-3 3M20 12v2.5a2.5 2.5 0 0 1-2.5 2.5H4M7 20l-3-3 3-3',
    stroke: true,
  },
  'repeat-one': {
    d:
      'M4 12V9.5A2.5 2.5 0 0 1 6.5 7H20M17 4l3 3-3 3M20 12v2.5a2.5 2.5 0 0 1-2.5 2.5H4M7 20l-3-3 3-3' +
      'M11 10.5l1.5-1v5',
    stroke: true,
  },
  note: {
    d: 'M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z',
    stroke: true,
  },
}

const icon = computed(() => icons[props.name])
</script>

<template>
  <svg
    class="media-icon"
    viewBox="0 0 24 24"
    aria-hidden="true"
    :fill="icon.stroke ? 'none' : 'currentColor'"
    :stroke="icon.stroke ? 'currentColor' : 'none'"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
  >
    <path :d="icon.d" />
  </svg>
</template>

<style scoped>
.media-icon {
  display: block;
  width: 1em;
  height: 1em;
}
</style>
