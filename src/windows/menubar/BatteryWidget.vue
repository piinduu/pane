<script setup lang="ts">
import BatteryIcon from '@/components/BatteryIcon.vue'
import { batteryLabel, useBattery } from '@/composables/useBattery'
import { openSystemPage } from '@/composables/systemPage'

const battery = useBattery()
</script>

<template>
  <button
    v-if="battery"
    class="bar-button bar-button--icon"
    :aria-label="batteryLabel(battery)"
    @click="openSystemPage('powerSettings')"
  >
    <BatteryIcon :battery="battery" />
  </button>
</template>
