<script setup lang="ts">
import { computed } from 'vue'
import { useClock } from '@/composables/useClock'
import { useClockFormat } from '@/composables/useClockFormat'
import { clockFormatters } from './clockFormat'

const now = useClock()
const format = useClockFormat()
const formatters = computed(() => clockFormatters(format.value))
</script>

<template>
  <time class="clock" :datetime="now.toISOString()">
    <span>{{ formatters.date(now) }}</span>
    <span>{{ formatters.time(now) }}</span>
  </time>
</template>

<style scoped>
.clock {
  display: flex;
  gap: 8px;
  padding: 0 6px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
</style>
