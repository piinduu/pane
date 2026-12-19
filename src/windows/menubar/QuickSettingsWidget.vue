<script setup lang="ts">
import QuickSettingsIcon from '@/components/QuickSettingsIcon.vue'
import { openSystemPage } from '@/composables/systemPage'
</script>

<template>
  <button
    class="bar-button bar-button--icon"
    aria-label="Quick settings"
    @click="openSystemPage('quickSettings')"
  >
    <QuickSettingsIcon />
  </button>
</template>
