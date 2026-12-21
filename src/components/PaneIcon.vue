<template>
  <svg class="pane-icon" viewBox="0 0 24 24" aria-hidden="true">
    <rect class="pane-icon__frame" x="2.5" y="2.5" width="19" height="19" rx="5" />
    <rect class="pane-icon__pane" x="6.2" y="6.2" width="4.6" height="11.6" rx="1.4" />
    <rect class="pane-icon__pane" x="13.2" y="6.2" width="4.6" height="5.4" rx="1.4" />
  </svg>
</template>

<style scoped>
.pane-icon {
  display: block;
  width: 1em;
  height: 1em;
}

.pane-icon__frame {
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
}

.pane-icon__pane {
  fill: currentColor;
}
</style>
