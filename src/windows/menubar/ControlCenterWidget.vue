<script setup lang="ts">
import { useTemplateRef } from 'vue'
import ControlCenterIcon from '@/components/ControlCenterIcon.vue'
import { toggleFlyout } from '@/windows/flyout/control'

const root = useTemplateRef('root')
</script>

<template>
  <!-- A press here must not reach the bar, which closes the flyout on any other press. -->
  <button
    ref="root"
    class="bar-button bar-button--icon"
    aria-label="Control center"
    @pointerdown.stop
    @click="toggleFlyout('controlCenter', root)"
  >
    <ControlCenterIcon />
  </button>
</template>
