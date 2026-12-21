<template>
  <svg class="pane-icon" viewBox="0 0 24 24" aria-hidden="true">
    <rect class="pane-icon__glass" x="3" y="3" width="18" height="18" rx="5.5" />
    <path class="pane-icon__shine" d="M7.4 10.6 10.6 7.4M7.4 15.6 15.6 7.4" />
  </svg>
</template>

<style scoped>
.pane-icon {
  display: block;
  width: 1em;
  height: 1em;
}

.pane-icon__glass {
  fill: currentColor;
  fill-opacity: 0.16;
  stroke: currentColor;
  stroke-width: 1.6;
}

.pane-icon__shine {
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
  stroke-linecap: round;
}
</style>
