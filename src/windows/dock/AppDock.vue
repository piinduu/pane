<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { computed, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useBackdrop } from '@/composables/useBackdrop'
import type { DockApp } from '@/bindings/DockApp'
import { activateApp, launchApp, useDockApps } from '@/composables/useDockApps'
import StartIcon from '@/components/StartIcon.vue'
import { openSystemPage } from '@/composables/systemPage'
import { useElementSize, type Size } from '@/composables/useElementSize'
import { useGlass } from '@/composables/useGlass'
import { closeFlyoutAndHiddenIcons } from '@/windows/flyout/control'
import DockPreviews from './DockPreviews.vue'
import { centredWithin, hidePreviews, PREVIEW_ROOM, sidesFor } from './previews'

/** CSS pixels the window reaches above the dock while a name shows. */
const NAME_ROOM = 40
/** Closest a name gets to the sides of the window, in CSS pixels. */
const NAME_INSET = 4
/** How long the mouse rests on a running app before the previews of its windows show. */
const PREVIEW_DELAY_MS = 500
/** Time to cross between an icon and its previews before they close. */
const LEAVE_GRACE_MS = 300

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
    hidePreviews()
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
function indexOf(key: string | null): number | null {
  const index = apps.value?.findIndex((app, i) => itemKey(app, i) === key) ?? -1
  return index === -1 ? null : index
}
/** The key of the Start button, which sits before the apps. */
const START = 'start'
const START_NAME = 'Start'
const hovered = computed(() => indexOf(hoveredKey.value))
const pointing = computed(() => hoveredKey.value === START || hovered.value !== null)

const hoveredApp = computed(() =>
  hovered.value === null ? undefined : apps.value?.[hovered.value],
)

// An app that closed under the mouse must not take the hover back if it opens again.
watch(hovered, (index) => {
  if (index === null && hoveredKey.value !== START) {
    hoveredKey.value = null
  }
})

// The previews of a running app's windows show once the mouse rests on it, and then follow the
// mouse from one running app to the next at once.
const previewKey = ref<string | null>(null)
const previewIndex = computed(() => indexOf(previewKey.value))
const previewApp = computed(() =>
  previewIndex.value === null ? undefined : apps.value?.[previewIndex.value],
)
let previewTimer: ReturnType<typeof setTimeout> | undefined
watch(hoveredKey, (key) => {
  clearTimeout(previewTimer)
  if (key === null || !hoveredApp.value?.running) {
    closePreviews()
  } else if (previewKey.value !== null) {
    previewKey.value = key
  } else {
    previewTimer = setTimeout(() => (previewKey.value = key), PREVIEW_DELAY_MS)
  }
})

// Moving from an icon to its previews leaves the dock for a moment.
let leaveTimer: ReturnType<typeof setTimeout> | undefined
let overPreviews = false
function leave() {
  clearTimeout(leaveTimer)
  if (previewKey.value === null) {
    hoveredKey.value = null
  } else {
    leaveTimer = setTimeout(() => (hoveredKey.value = null), LEAVE_GRACE_MS)
  }
}
function stay() {
  clearTimeout(leaveTimer)
}
function enterPreviews() {
  overPreviews = true
  stay()
}
function leavePreviews() {
  overPreviews = false
  leave()
}

const previewSize = shallowRef<Size | null>(null)
const previewLayout = shallowRef<{ left: number; above: number } | null>(null)

function closePreviews() {
  clearTimeout(previewTimer)
  previewKey.value = null
  previewSize.value = null
  previewLayout.value = null
  // Previews that go from under the mouse never hear it leave.
  if (overPreviews) {
    overPreviews = false
    hoveredKey.value = null
  }
}

// Start opens just above the dock, where its name would show under it, so the name hides until
// the mouse leaves.
const startOpened = ref(false)
function openStart() {
  startOpened.value = true
  openSystemPage('start')
}

function activate(app: DockApp) {
  closePreviews()
  activateApp(app.id)
}

function onPreviewSize(size: Size | null) {
  if (size === null) {
    closePreviews()
  } else {
    previewSize.value = size
  }
}

const previews = useTemplateRef<{ $el: unknown }>('previews')

// Centred over its icon but kept on the screen, which the window can widen to on both sides.
// Measured before the window is asked to grow, so that it grows once and to the right size.
watch(
  [previewSize, previewIndex, size],
  () => {
    const element = previews.value?.$el
    const button = buttonAt(previewIndex.value)
    if (!(element instanceof HTMLElement) || !button || !frame.value || !previewSize.value) {
      return
    }
    const bounds = frame.value.getBoundingClientRect()
    const icon = button.getBoundingClientRect()
    const aside = (window.screen.width - bounds.width) / 2
    previewLayout.value = {
      left: centredWithin(
        icon.left - bounds.left + icon.width / 2,
        previewSize.value.width,
        PREVIEW_ROOM - aside,
        bounds.width + aside - PREVIEW_ROOM,
      ),
      above: bounds.top - element.getBoundingClientRect().top + PREVIEW_ROOM,
    }
  },
  { flush: 'post' },
)

interface Room {
  for: 'none' | 'name' | 'previews'
  above: number
  sides: number
  clipped: boolean
}

// The window always keeps the room for a name, and Rust clips it away while there is none, so it
// covers nothing: a window that resizes under the mouse makes the page hear it leave and enter
// again, and the dock would bob up and down. While previews are laid out it keeps the room it had,
// so it does not shrink in between: from the name to the previews, or from one app's previews to
// the next.
const IDLE_ROOM: Room = { for: 'none', above: NAME_ROOM, sides: 0, clipped: true }
const wantedRoom = computed<Room>((previous = IDLE_ROOM) => {
  if (previewKey.value !== null) {
    if (!previewLayout.value || !previewSize.value || !size.value) {
      return { ...previous, for: 'none' }
    }
    const { left, above } = previewLayout.value
    return {
      for: 'previews',
      above: Math.ceil(above),
      sides: Math.ceil(sidesFor(left, previewSize.value.width, size.value.width, PREVIEW_ROOM)),
      clipped: false,
    }
  }
  return pointing.value && !startOpened.value
    ? { for: 'name', above: NAME_ROOM, sides: 0, clipped: false }
    : IDLE_ROOM
})
const roomKey = (room: Room) => `${room.for}:${reachKey(room)}`
const reachKey = (room: Room) => `${room.above}:${room.sides}:${room.clipped}`

// What the window has grown to. What shows in the room waits for it, or it would show cut off by
// the edges of the window for a moment. Only the reply to the latest request counts: an older one
// is about a size the window has left.
const grantedRoom = ref('')
let latestRequest = 0
watch(
  () => roomKey(wantedRoom.value),
  (key, before) => {
    const room = wantedRoom.value
    if (before !== undefined && reachKey(room) === before.slice(before.indexOf(':') + 1)) {
      grantedRoom.value = key
      return
    }
    const request = ++latestRequest
    hidePreviews()
    invoke('set_dock_reach', { above: room.above, sides: room.sides, clipped: room.clipped })
      .then(() => {
        if (request === latestRequest) {
          grantedRoom.value = roomKey(room)
        }
      })
      .catch((error: unknown) => {
        console.error('the dock could not change its room around it:', error)
      })
  },
  { immediate: true },
)
const granted = (kind: Room['for']) =>
  wantedRoom.value.for === kind && grantedRoom.value === roomKey(wantedRoom.value)

const hoveredName = computed(() => {
  if (!granted('name')) {
    return undefined
  }
  if (hoveredKey.value === START) {
    return START_NAME
  }
  return hoveredApp.value?.name
})
const previewsReady = computed(() => granted('previews'))

// A hidden page may never hear the mouse leave, and the window would come back with its room
// still covering the windows there.
function forgetHoverWhenHidden() {
  if (document.hidden) {
    closePreviews()
    hoveredKey.value = null
  }
}
onMounted(() => {
  document.addEventListener('visibilitychange', forgetHoverWhenHidden)
  // Thumbnails Rust kept from before a reload of the page would show over it.
  hidePreviews(true)
})
onUnmounted(() => {
  document.removeEventListener('visibilitychange', forgetHoverWhenHidden)
  clearTimeout(previewTimer)
  clearTimeout(leaveTimer)
})

const nameTag = useTemplateRef<HTMLElement>('nameTag')
const startButton = useTemplateRef<HTMLElement>('startButton')
const nameLeft = ref(0)

// Centred over its icon, but kept inside the window: a long name over the first or last icon
// would otherwise be cut off. One wider than the window is shortened with an ellipsis.
watch(
  // The index too: an app before the one under the mouse can close and move it.
  [hoveredName, hoveredKey, hovered],
  () => {
    const button = hoveredKey.value === START ? startButton.value : buttonAt(hovered.value)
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

// Refs collected in a v-for keep no order, so a button is looked up by position.
function buttonAt(index: number | null): HTMLElement | undefined {
  return index === null
    ? undefined
    : (frame.value?.querySelector<HTMLElement>(`[data-index="${index}"]`) ?? undefined)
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
    <DockPreviews
      v-if="previewApp && previewKey"
      :id="previewApp.id"
      ref="previews"
      :key="previewKey"
      class="dock__previews"
      :left="previewLayout?.left ?? 0"
      :name="previewApp.name"
      :icon="previewApp.icon"
      :tone="glass?.tone ?? null"
      :ready="previewsReady"
      @size="onPreviewSize"
      @done="closePreviews"
      @pointerenter="enterPreviews"
      @pointerleave="leavePreviews"
      @pointerdown="closeFlyoutAndHiddenIcons"
    />
    <nav
      class="dock"
      :style="style"
      aria-label="Dock"
      @pointerdown="closeFlyoutAndHiddenIcons"
      @pointerenter="stay"
      @pointerleave="leave"
    >
      <button
        ref="startButton"
        class="dock__app"
        :class="{ 'dock__app--lifted': hoveredKey === START }"
        type="button"
        :aria-label="START_NAME"
        @pointerenter="hoveredKey = START"
        @pointerleave="startOpened = false"
        @click="openStart"
        @mousedown.middle.prevent
      >
        <span class="dock__icon dock__tile dock__start" aria-hidden="true">
          <StartIcon />
        </span>
      </button>
      <span
        v-if="apps.length"
        class="dock__separator"
        role="separator"
        aria-orientation="vertical"
      />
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
          :data-index="index"
          type="button"
          :aria-label="app.name"
          @pointerenter="hoveredKey = itemKey(app, index)"
          @click="activate(app)"
          @mousedown.middle.prevent
          @auxclick.middle="launchApp(app.id)"
        >
          <img v-if="app.icon" class="dock__icon" :src="app.icon" alt="" draggable="false" />
          <span v-else class="dock__icon dock__tile dock__missing" aria-hidden="true">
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
  /* Centred, so that the dock stays put when the window widens on both sides. */
  left: 50%;
  transform: translateX(-50%);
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

/* An icon the page draws itself, on a tile the size of an app's. */
.dock__tile {
  display: grid;
  place-items: center;
  border-radius: var(--dock-tile-radius);
  background: var(--glass-border);
}

.dock__missing {
  font-size: 20px;
  font-weight: 600;
}

.dock__start {
  font-size: calc(var(--dock-icon-size) * 0.55);
}

.dock__previews {
  position: absolute;
  bottom: calc(100% - var(--dock-room-top) + var(--dock-label-gap));
}

/* Above the dock there can be windows, which the page cannot blur, so the name is nearly
   opaque. It still takes the dock's tone. */
.dock__name {
  position: absolute;
  bottom: calc(100% - var(--dock-room-top) + var(--dock-label-gap));
  overflow: hidden;
  padding: 4px 10px;
  border-radius: var(--dock-name-radius);
  background: var(--glass-solid);
  box-shadow:
    inset 0 0 0 1px var(--glass-border),
    var(--dock-label-shadow);
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 12px;
  pointer-events: none;
}

.frame--light .dock__name {
  background: var(--dock-light-label);
  box-shadow: var(--dock-light-label-edge), var(--dock-label-shadow);
}

.frame--dark .dock__name {
  background: var(--dock-dark-label);
  box-shadow: var(--dock-dark-label-edge), var(--dock-label-shadow);
}
</style>
