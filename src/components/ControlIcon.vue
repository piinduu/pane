<script setup lang="ts">
export type ControlIconName = 'wifi' | 'bluetooth' | 'moon' | 'more' | 'chevron' | 'check'

defineProps<{ name: ControlIconName }>()

const PATHS: Record<ControlIconName, string> = {
  wifi:
    'M12 18.5h.01M9.53 16.03a3.5 3.5 0 0 1 4.94 0M7.05 13.55a7 7 0 0 1 9.9 0' +
    'M4.58 11.08a10.5 10.5 0 0 1 14.84 0',
  bluetooth: 'M7 7.5l10 9-5 4.5V3l5 4.5-10 9',
  moon: 'M19.5 14.5A7.5 7.5 0 1 1 9.5 4.5a6 6 0 0 0 10 10z',
  // Two sliders: the settings that Windows' own panel has and this one does not.
  more: 'M4 8h8M16 8h4M4 16h3M11 16h9M14 6v4M9 14v4',
  chevron: 'M9 6l6 6-6 6',
  check: 'M5 12.5l4.5 4.5L19 7.5',
}
</script>

<template>
  <svg
    class="control-icon"
    viewBox="0 0 24 24"
    aria-hidden="true"
    fill="none"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
    :data-name="name"
  >
    <path :d="PATHS[name]" />
  </svg>
</template>

<style scoped>
.control-icon {
  display: block;
  width: 1em;
  height: 1em;
}
</style>
