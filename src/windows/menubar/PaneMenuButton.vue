<script setup lang="ts">
import { useTemplateRef } from 'vue'
import PaneIcon from '@/components/PaneIcon.vue'
import { toggleFlyout } from '@/windows/flyout/control'

const root = useTemplateRef('root')
</script>

<template>
  <!-- A press here must not reach the bar, which closes the flyout on any other press. -->
  <button
    ref="root"
    class="bar-button bar-button--icon pane-menu-button"
    aria-label="Pane menu"
    aria-haspopup="menu"
    @pointerdown.stop
    @click="toggleFlyout('pane', root)"
  >
    <PaneIcon />
  </button>
</template>

<style scoped>
.pane-menu-button {
  width: 32px;
  font-size: 20px;
}
</style>
