<script setup lang="ts">
import { useTemplateRef } from 'vue'
import { toggleFlyout } from '@/windows/flyout/control'

const root = useTemplateRef('root')
</script>

<template>
  <!-- A press here must not reach the bar, which closes the flyout on any other press. -->
  <button
    ref="root"
    class="bar-button pane-menu-button"
    aria-label="Pane menu"
    aria-haspopup="menu"
    @pointerdown.stop
    @click="toggleFlyout('pane', root)"
  >
    Pane
  </button>
</template>

<style scoped>
/* The name keeps the place it had in the bar: the button grows around it. */
.pane-menu-button {
  flex: none;
  margin-left: -8px;
  padding: 0 8px;
  font-weight: 600;
}
</style>
