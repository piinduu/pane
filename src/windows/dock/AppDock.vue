<script setup lang="ts"></script>

<template>
  <nav class="dock" aria-label="Dock"></nav>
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
