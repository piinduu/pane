<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { useTemplateRef, watch } from 'vue'
import { launchApp, useDockApps } from '@/composables/useDockApps'
import { useElementSize } from '@/composables/useElementSize'

const apps = useDockApps()
const dock = useTemplateRef<HTMLElement>('dock')
const size = useElementSize(dock)

// The dock is laid out at its natural size and Rust fits the window to it, so the window never
// covers more of the screen than the dock itself.
watch(size, (size) => {
  if (size) {
    invoke('set_dock_size', { width: size.width, height: size.height }).catch((error: unknown) => {
      console.error('the dock size could not be sent:', error)
    })
  }
})

// The dock never takes focus, so the flyout does not lose it when the dock is clicked.
function closeFlyout() {
  invoke('close_flyout').catch((error: unknown) => {
    console.error('the now playing flyout could not be closed:', error)
  })
}
</script>

<template>
  <nav v-if="apps" ref="dock" class="dock" aria-label="Dock" @pointerdown="closeFlyout">
    <!-- The same app can be pinned twice, so the id alone is no key. -->
    <button
      v-for="(app, index) in apps"
      :key="`${index}:${app.id}`"
      class="dock__app"
      type="button"
      :title="app.name"
      :aria-label="app.name"
      @click="launchApp(app.id)"
    >
      <img v-if="app.icon" class="dock__icon" :src="app.icon" alt="" draggable="false" />
      <span v-else class="dock__icon dock__icon--missing" aria-hidden="true">
        {{ app.name.charAt(0) }}
      </span>
    </button>
  </nav>
</template>

<style scoped>
.dock {
  display: flex;
  gap: var(--dock-gap);
  width: max-content;
  /* An empty dock still shows, so the user can tell Pane is running. */
  min-width: calc(var(--dock-icon-size) + 2 * var(--dock-padding) + 2px);
  min-height: calc(var(--dock-icon-size) + 2 * var(--dock-padding) + 2px);
  padding: var(--dock-padding);
  border-radius: var(--dock-radius);
  background: var(--glass-solid);
  border: 1px solid var(--glass-border);
}

.dock__app {
  flex: none;
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
}

.dock__icon {
  display: block;
  width: var(--dock-icon-size);
  height: var(--dock-icon-size);
  transition: transform 120ms ease-out;
}

/* Small enough to stay inside the dock's padding, which is all the window has. */
.dock__app:hover .dock__icon {
  transform: scale(1.08);
}

.dock__app:active .dock__icon {
  transform: scale(0.92);
}

@media (prefers-reduced-motion: reduce) {
  .dock__app:hover .dock__icon,
  .dock__app:active .dock__icon {
    transform: none;
  }
}

.dock__icon--missing {
  display: grid;
  place-items: center;
  border-radius: 12px;
  background: var(--glass-border);
  font-size: 20px;
  font-weight: 600;
}
</style>
