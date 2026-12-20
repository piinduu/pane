<script setup lang="ts">
const CELLS = [1.5, 9.5, 17.5]
</script>

<template>
  <svg class="start-icon" viewBox="0 0 24 24" aria-hidden="true">
    <template v-for="y in CELLS" :key="y">
      <rect v-for="x in CELLS" :key="x" :x="x" :y="y" width="5" height="5" rx="1.5" />
    </template>
  </svg>
</template>

<style scoped>
.start-icon {
  display: block;
  width: 1em;
  height: 1em;
}

rect {
  fill: currentColor;
}
</style>
