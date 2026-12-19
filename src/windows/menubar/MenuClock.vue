<script setup lang="ts">
import { computed } from 'vue'
import { useClock } from '@/composables/useClock'
import { useClockFormat } from '@/composables/useClockFormat'
import { openSystemPage } from '@/composables/systemPage'
import { clockFormatters } from './clockFormat'

const now = useClock()
const format = useClockFormat()
const formatters = computed(() => clockFormatters(format.value))
const date = computed(() => formatters.value.date(now.value))
const time = computed(() => formatters.value.time(now.value))
const label = computed(() => `${formatters.value.full(now.value)}, notifications and calendar`)
</script>

<template>
  <button class="bar-button clock" :aria-label="label" @click="openSystemPage('notifications')">
    <time :datetime="now.toISOString()">
      <span>{{ date }}</span>
      <span>{{ time }}</span>
    </time>
  </button>
</template>

<style scoped>
.clock {
  padding: 0 6px;
}

.clock time {
  display: flex;
  gap: 8px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
</style>
