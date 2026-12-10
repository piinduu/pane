<script setup lang="ts"></script>

<template>
  <header class="menubar">
    <span class="menubar__title">Pane</span>
  </header>
</template>

<style scoped>
.menubar {
  display: flex;
  align-items: center;
  height: var(--menubar-height);
  padding: 0 12px;
  background: var(--glass-tint);
  border-bottom: 1px solid var(--glass-border);
}

.menubar__title {
  font-weight: 600;
}
</style>
