<script setup lang="ts">
import { computed } from 'vue'

const props = defineProps<{ level: number; muted: boolean }>()

const SPEAKER = 'M4 9.5h3l4.5-4v13l-4.5-4H4a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z'
const CROSS = 'M16 9.5l5 5M21 9.5l-5 5'
const WAVES = [
  'M15 9.5a3.5 3.5 0 0 1 0 5',
  'M17.5 7a7 7 0 0 1 0 10',
  'M20 4.5a10.5 10.5 0 0 1 0 15',
]

const waves = computed(() => {
  if (props.muted || props.level === 0) {
    return 0
  }
  return props.level < 34 ? 1 : props.level < 67 ? 2 : 3
})
const path = computed(() =>
  waves.value === 0 ? SPEAKER + CROSS : SPEAKER + WAVES.slice(0, waves.value).join(''),
)
</script>

<template>
  <svg
    class="volume-icon"
    viewBox="0 0 24 24"
    aria-hidden="true"
    fill="none"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
    :data-waves="waves"
  >
    <path :d="path" />
  </svg>
</template>

<style scoped>
.volume-icon {
  display: block;
  width: 1em;
  height: 1em;
}
</style>
