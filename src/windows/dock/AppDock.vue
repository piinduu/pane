<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { computed, onMounted, onUnmounted, ref, useTemplateRef, watch } from 'vue'
import { useBackdrop } from '@/composables/useBackdrop'
import type { DockApp } from '@/bindings/DockApp'
import { activateApp, launchApp, useDockApps } from '@/composables/useDockApps'
import { useElementSize } from '@/composables/useElementSize'
import { useGlass } from '@/composables/useGlass'

/** CSS pixels the window reaches above the dock while a name shows. */
const OVERHANG = 40
/** Closest a name gets to the sides of the window, in CSS pixels. */
const NAME_INSET = 4

const apps = useDockApps()
// Rust sends the pinned apps first, so the running apps that are not pinned start here.
const firstUnpinned = computed(() => apps.value?.findIndex((app) => !app.pinned) ?? -1)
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

// The same app can be pinned twice, so the id alone is no key for a pinned one. One that is not
// pinned is keyed by id, so that it keeps its element when one before it closes.
function itemKey(app: DockApp, index: number): string {
  return app.pinned ? `pinned:${index}:${app.id}` : `unpinned:${app.id}`
}

// Kept by key and not by position: the list changes on its own as apps open and close, and the
// icon under the mouse must stay the same app.
const hoveredKey = ref<string | null>(null)
const hovered = computed(() => {
  const index = apps.value?.findIndex((app, i) => itemKey(app, i) === hoveredKey.value) ?? -1
  return index === -1 ? null : index
})
// Whether the window has grown above the dock. The name waits for it, or it would show cut off
// by the top of the window for a moment.
const raised = ref(false)
const hoveredName = computed(() => {
  const app = hovered.value === null ? undefined : apps.value?.[hovered.value]
  return raised.value ? app?.name : undefined
})

// The room above the dock covers whatever is there, so the window only has it while a name shows.
// Only the reply to the latest request counts: an older one is about a size the window has left.
let latestRequest = 0
watch(
  () => hovered.value !== null,
  (wanted) => {
    const request = ++latestRequest
    if (!wanted) {
      raised.value = false
      // An app that closed under the mouse must not take the hover back if it opens again.
      hoveredKey.value = null
    }
    invoke('set_dock_overhang', { overhang: wanted ? OVERHANG : 0 })
      .then(() => {
        if (request === latestRequest) {
          raised.value = wanted
        }
      })
      .catch((error: unknown) => {
        console.error('the dock could not change its room above:', error)
      })
  },
)

// A hidden page may never hear the mouse leave, and the window would come back with its room
// above still covering the windows there.
function forgetHoverWhenHidden() {
  if (document.hidden) {
    hoveredKey.value = null
  }
}
onMounted(() => document.addEventListener('visibilitychange', forgetHoverWhenHidden))
onUnmounted(() => document.removeEventListener('visibilitychange', forgetHoverWhenHidden))

const nameTag = useTemplateRef<HTMLElement>('nameTag')
const nameLeft = ref(0)

// Centred over its icon, but kept inside the window: a long name over the first or last icon
// would otherwise be cut off. One wider than the window is shortened with an ellipsis.
watch(
  [hoveredName, hovered],
  () => {
    // Refs collected in a v-for keep no order, so the button is looked up by position.
    const button =
      hovered.value === null
        ? undefined
        : frame.value?.querySelectorAll<HTMLElement>('.dock__app')[hovered.value]
    if (!button || !nameTag.value || !frame.value) {
      return
    }
    const bounds = frame.value.getBoundingClientRect()
    const icon = button.getBoundingClientRect()
    const width = nameTag.value.offsetWidth
    const centre = icon.left - bounds.left + icon.width / 2
    const max = bounds.width - width - NAME_INSET
    nameLeft.value = Math.max(NAME_INSET, Math.min(centre - width / 2, max))
  },
  { flush: 'post' },
)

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
    <span
      v-if="hoveredName"
      ref="nameTag"
      class="dock__name"
      :style="{ left: `${nameLeft}px`, maxWidth: `calc(100% - ${2 * NAME_INSET}px)` }"
      aria-hidden="true"
    >
      {{ hoveredName }}
    </span>
    <nav
      class="dock"
      :style="style"
      aria-label="Dock"
      @pointerdown="closeFlyout"
      @pointerleave="hoveredKey = null"
    >
      <template v-for="(app, index) in apps" :key="itemKey(app, index)">
        <span
          v-if="index === firstUnpinned && index > 0"
          class="dock__separator"
          role="separator"
          aria-orientation="vertical"
        />
        <button
          class="dock__app"
          :class="{ 'dock__app--lifted': hovered === index, 'dock__app--running': app.running }"
          type="button"
          :aria-label="app.name"
          @pointerenter="hoveredKey = itemKey(app, index)"
          @click="activateApp(app.id)"
          @mousedown.middle.prevent
          @auxclick.middle="launchApp(app.id)"
        >
          <img v-if="app.icon" class="dock__icon" :src="app.icon" alt="" draggable="false" />
          <span v-else class="dock__icon dock__icon--missing" aria-hidden="true">
            {{ app.name.charAt(0) }}
          </span>
          <span class="dock__dot" aria-hidden="true" />
        </button>
      </template>
    </nav>
  </div>
</template>

<style scoped>
/* Room around the dock for its shadow, anchored to the bottom of the window so that the dock
   stays put when the window grows upwards. The band of screen the dock reserves holds only
   wallpaper, so the transparent room covers nothing. The strip under it is `MARGIN` in
   `src-tauri/src/desktop/dock.rs`. */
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

/* The wallpaper behind the dock, already blurred by Rust for the window without its room above,
   with a tint and a sheen on top. The filter runs once on a still image. */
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

/* Laid out from the dock, not the window, so that the window growing does not stretch it. */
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
  position: relative;
  flex: none;
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  /* Once, when an app joins the dock: nothing moves while the dock is left alone. */
  animation: dock-appear 180ms ease-out;
}

@keyframes dock-appear {
  from {
    opacity: 0;
  }
}

/* Centred in the band under the icons, and still while the icon lifts. */
.dock__dot {
  position: absolute;
  left: calc(50% - var(--dock-dot-size) / 2);
  bottom: calc(-1 * (var(--dock-padding-bottom) + var(--dock-dot-size)) / 2);
  width: var(--dock-dot-size);
  height: var(--dock-dot-size);
  border-radius: 50%;
  background: currentColor;
  opacity: 0;
  transition: opacity 180ms ease-out;
}

.dock__app--running .dock__dot {
  opacity: var(--dock-dot-opacity);
}

.dock__separator {
  flex: none;
  align-self: center;
  width: 1px;
  height: calc(var(--dock-icon-size) * 0.8);
  margin-inline: var(--dock-separator-space);
  background: currentColor;
  opacity: var(--dock-separator-opacity);
}

.dock__icon {
  display: block;
  width: var(--dock-icon-size);
  height: var(--dock-icon-size);
  /* A picture of its own from config.toml need not be square. */
  object-fit: contain;
  transform-origin: bottom center;
  transition: transform 140ms ease-out;
}

/* Stays inside the room above the dock that the window always has. */
.dock__app--lifted .dock__icon {
  transform: translateY(calc(-1 * var(--dock-lift))) scale(1.1);
}

.dock__app:active .dock__icon {
  transform: scale(0.92);
}

@media (prefers-reduced-motion: reduce) {
  .dock__app--lifted .dock__icon,
  .dock__app:active .dock__icon {
    transform: none;
  }

  .dock__app {
    animation: none;
  }

  .dock__dot {
    transition: none;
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

/* Above the dock there can be windows, which the page cannot blur, so the name is nearly
   opaque. It still takes the dock's tone. */
.dock__name {
  position: absolute;
  bottom: calc(100% - var(--dock-room-top) + var(--dock-name-gap));
  overflow: hidden;
  padding: 4px 10px;
  border-radius: var(--dock-name-radius);
  background: var(--glass-solid);
  box-shadow:
    inset 0 0 0 1px var(--glass-border),
    var(--dock-name-shadow);
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 12px;
  pointer-events: none;
}

.frame--light .dock__name {
  background: var(--dock-light-name);
  box-shadow: var(--dock-light-name-edge), var(--dock-name-shadow);
}

.frame--dark .dock__name {
  background: var(--dock-dark-name);
  box-shadow: var(--dock-dark-name-edge), var(--dock-name-shadow);
}
</style>
