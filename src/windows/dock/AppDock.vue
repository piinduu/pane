<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'

// The dock never takes focus, so the flyout does not lose it when the dock is clicked.
function closeFlyout() {
  invoke('close_flyout').catch((error: unknown) => {
    console.error('the now playing flyout could not be closed:', error)
  })
}
</script>

<template>
  <nav class="dock" aria-label="Dock" @pointerdown="closeFlyout"></nav>
</template>

<style scoped>
.dock {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  height: 100%;
  padding: var(--dock-padding);
  border-radius: var(--dock-radius);
  background: var(--glass-solid);
  border: 1px solid var(--glass-border);
}
</style>
