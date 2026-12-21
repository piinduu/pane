<template>
  <svg class="pane-icon" viewBox="0 0 24 24" aria-hidden="true">
    <rect
      class="pane-icon__pane pane-icon__pane--clear"
      x="2"
      y="2"
      width="9.5"
      height="9.5"
      rx="3"
    />
    <rect
      class="pane-icon__pane pane-icon__pane--soft"
      x="12.5"
      y="2"
      width="9.5"
      height="9.5"
      rx="3"
    />
    <rect
      class="pane-icon__pane pane-icon__pane--soft"
      x="2"
      y="12.5"
      width="9.5"
      height="9.5"
      rx="3"
    />
    <rect
      class="pane-icon__pane pane-icon__pane--clear"
      x="12.5"
      y="12.5"
      width="9.5"
      height="9.5"
      rx="3"
    />
  </svg>
</template>

<style scoped>
.pane-icon {
  display: block;
  width: 1em;
  height: 1em;
}

.pane-icon__pane {
  fill: currentColor;
}

.pane-icon__pane--soft {
  fill-opacity: 0.5;
}
</style>
