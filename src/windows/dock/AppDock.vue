<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { computed, useTemplateRef, watch } from 'vue'
import { useBackdrop } from '@/composables/useBackdrop'
import { launchApp, useDockApps } from '@/composables/useDockApps'
import { useElementSize } from '@/composables/useElementSize'
import { useGlass } from '@/composables/useGlass'

const apps = useDockApps()
const frame = useTemplateRef<HTMLElement>('frame')
const size = useElementSize(frame)

const backdrop = useBackdrop()
const glassAllowed = useGlass()
const glass = computed(() => (glassAllowed.value ? backdrop.value : null))
const style = computed(() => (glass.value ? { '--backdrop': `url(${glass.value.url})` } : {}))

// The dock is laid out at its natural size and Rust fits the window to it, so the window never
// covers more of the screen than the dock and its shadow.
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
  <div
    v-if="apps"
    ref="frame"
    class="frame"
    :class="glass ? ['frame--glass', `frame--${glass.tone}`] : []"
  >
    <nav class="dock" :style="style" aria-label="Dock" @pointerdown="closeFlyout">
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
  </div>
</template>

<style scoped>
/* Room around the dock for its shadow, anchored to the bottom of the window. The band of screen
   the dock reserves holds only wallpaper, so the transparent room covers nothing. The strip under
   it is `MARGIN` in `src-tauri/src/desktop/dock.rs`. */
.frame {
  position: fixed;
  left: 0;
  bottom: var(--dock-margin);
  width: max-content;
  padding: var(--dock-room-top) var(--dock-room-x) 0;
}

/* On glass the colours follow the wallpaper behind the dock, not the Windows theme. */
.frame--light {
  color: var(--glass-light-text);
}

.frame--dark {
  color: var(--glass-dark-text);
}

.dock {
  position: relative;
  isolation: isolate;
  display: flex;
  gap: var(--dock-gap);
  /* An empty dock still shows, so the user can tell Pane is running. */
  min-width: calc(var(--dock-icon-size) + 2 * var(--dock-padding-x));
  min-height: calc(var(--dock-icon-size) + var(--dock-padding-top) + var(--dock-padding-bottom));
  /* The extra space at the bottom is for the mark of an open app. */
  padding: var(--dock-padding-top) var(--dock-padding-x) var(--dock-padding-bottom);
  border-radius: var(--dock-radius);
  background: var(--glass-solid);
  box-shadow:
    inset 0 0 0 1px var(--glass-border),
    var(--dock-shadow);
}

/* The wallpaper behind the dock, already blurred by Rust for the window, with a tint and a sheen
   on top. The filter runs once on a still image. */
.frame--glass .dock {
  background: none;
}

.frame--glass .dock::before,
.frame--glass .dock::after {
  content: '';
  position: absolute;
  inset: 0;
  z-index: -1;
  border-radius: inherit;
}

/* Laid out from the dock: the strip Rust blurred covers the whole window around it. */
.frame--glass .dock::before {
  background: var(--backdrop) calc(-1 * var(--dock-room-x)) calc(-1 * var(--dock-room-top)) /
    calc(100% + 2 * var(--dock-room-x)) calc(100% + var(--dock-room-top) + var(--dock-margin))
    no-repeat;
  filter: saturate(var(--glass-saturation));
}

.frame--light .dock {
  box-shadow: var(--dock-light-shadow);
}

.frame--light .dock::after {
  background: var(--dock-light-sheen), var(--dock-light-tint);
  box-shadow: var(--dock-light-edge);
}

.frame--dark .dock {
  box-shadow: var(--dock-dark-shadow);
}

.frame--dark .dock::after {
  background: var(--dock-dark-sheen), var(--dock-dark-tint);
  box-shadow: var(--dock-dark-edge);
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

/* Small enough to stay inside the room above the dock that the window has. */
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
