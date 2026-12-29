<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { computed, nextTick, onMounted, onUnmounted, ref, useTemplateRef, watch } from 'vue'
import { useBackdrop } from '@/composables/useBackdrop'
import type { DockApp } from '@/bindings/DockApp'
import { activateApp, launchApp, useDockApps } from '@/composables/useDockApps'
import StartIcon from '@/components/StartIcon.vue'
import { openSystemPage } from '@/composables/systemPage'
import { useElementSize } from '@/composables/useElementSize'
import { GLIDE_MS, isLeaving, markLeaving, useDockGlide } from '@/composables/useDockGlide'
import { useDockMove } from '@/composables/useDockMove'
import { useDockScale } from '@/composables/useDockScale'
import { useGlass } from '@/composables/useGlass'
import { useInSight } from '@/composables/useInSight'
import { closeFlyoutAndHiddenIcons } from '@/windows/flyout/control'
import DockPreviews from './DockPreviews.vue'
import type { ShownArea } from '@/bindings/ShownArea'
import {
  centredWithin,
  clearPreviews,
  hidePreviews,
  PREVIEW_ROOM,
  type PreviewSpot,
} from './previews'

/** Room the window shows around a name, for its shadow. */
const NAME_SHADOW = 16
/** Closest a name gets to the sides of the window, in CSS pixels. */
const NAME_INSET = 4
const PREVIEW_DELAY_MS = 500
/** Time to cross between an icon and its previews before they close. */
const LEAVE_GRACE_MS = 300

const apps = useDockApps()
// Rust sends the pinned apps first, so the running apps that are not pinned start here.
const firstUnpinned = computed(() => apps.value?.findIndex((app) => !app.pinned) ?? -1)
const frame = useTemplateRef<HTMLElement>('frame')
const size = useElementSize(frame)

useDockScale()
const backdrop = useBackdrop()
const glassAllowed = useGlass()
const glass = computed(() => (glassAllowed.value ? backdrop.value : null))
const style = computed(() => (glass.value ? { '--backdrop': `url(${glass.value.url})` } : {}))

// The same app can be pinned twice, so the id alone is no key for a pinned one.
const keys = computed(() => {
  const times = new Map<string, number>()
  return (apps.value ?? []).map((app) => {
    if (!app.pinned) {
      return `unpinned:${app.id}`
    }
    const time = times.get(app.id) ?? 0
    times.set(app.id, time + 1)
    return `pinned:${time}:${app.id}`
  })
})

type DockItem =
  { kind: 'separator'; key: string } | { kind: 'app'; key: string; app: DockApp; index: number }
const items = computed<DockItem[]>(() =>
  (apps.value ?? []).flatMap((app, index): DockItem[] => {
    const item: DockItem = { kind: 'app', key: keys.value[index]!, app, index }
    return index > 0 && index === firstUnpinned.value
      ? [{ kind: 'separator', key: 'separator' }, item]
      : [item]
  }),
)

// The dock is laid out at its natural size and Rust reserves that band of the screen for it.
const windowSize = useDockGlide(frame, size, items)
watch(windowSize, (size) => {
  if (size) {
    invoke('set_dock_size', { width: size.width, height: size.height }).catch((error: unknown) => {
      console.error('the dock size could not be sent:', error)
    })
  }
})

// Kept by key and not by position: the list changes on its own as apps open and close, and the
// icon under the mouse must stay the same app.
const hoveredKey = ref<string | null>(null)
function indexOf(key: string | null): number | null {
  const index = key === null ? -1 : keys.value.indexOf(key)
  return index === -1 ? null : index
}
const START = 'start'
const START_NAME = 'Start'
const hovered = computed(() => indexOf(hoveredKey.value))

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
/** The app whose previews the window shows: the one before `previewKey` until its own are ready. */
const shownKey = ref<string | null>(null)
const previewed = computed(() => {
  if (previewKey.value === null) {
    return []
  }
  return [...new Set([shownKey.value, previewKey.value])].flatMap((key) => {
    const index = indexOf(key)
    const app = index === null ? undefined : apps.value?.[index]
    return key !== null && index !== null && app ? [{ key, index, app }] : []
  })
})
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

function closePreviews() {
  clearTimeout(previewTimer)
  previewKey.value = null
  shownKey.value = null
  hidePreviews()
  // Previews that go from under the mouse never hear it leave.
  if (overPreviews) {
    overPreviews = false
    hoveredKey.value = null
  }
}

// What showed above the dock stays behind on the monitor it leaves.
const moving = useDockMove(forgetHover)
const inSight = useInSight()
watch(inSight, forgetHover)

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

const nameLeft = ref(0)

const previewSpots = ref(new Map<string, PreviewSpot>())
watch(
  [previewed, size],
  () => {
    if (!frame.value) {
      return
    }
    const { left } = frame.value.getBoundingClientRect()
    const min = PREVIEW_ROOM - left
    const max = window.innerWidth - left - PREVIEW_ROOM
    const spots = new Map<string, PreviewSpot>()
    for (const { key, index } of previewed.value) {
      const button = buttonAt(index)
      if (button) {
        spots.set(key, { centre: centreOf(button), min, max })
      }
    }
    previewSpots.value = spots
  },
  { flush: 'post' },
)

// The name stays until the previews show, and does not come back between two running apps.
const hoveredName = computed(() => {
  if (shownKey.value !== null) {
    return undefined
  }
  if (hoveredKey.value === START) {
    return startOpened.value ? undefined : START_NAME
  }
  return hoveredApp.value?.name
})

// The window spans the screen above the dock and never resizes: a window that resizes under the
// mouse makes the page hear it leave and enter again, and the dock would bob up and down. Rust
// clips away all of it but the dock and what the page shows past it, so the rest covers nothing.
const nameTag = useTemplateRef<HTMLElement>('nameTag')
let shownAreas = ''
let latestShow = 0
let windowShowsAreas = true
/** The app under the mouse, once its previews are laid out. */
let laidOutKey: string | undefined
let measuring = false
watch(
  // The size too: the dock stays centred, so what shows above it moves as it grows or shrinks.
  [nameTag, previewed, hoveredName, nameLeft, size, moving],
  measureAreas,
  { immediate: true },
)
function measureAreas() {
  // Measured once everything has moved: the name and the previews are placed by other watchers
  // that run after the one that calls this.
  if (!measuring) {
    measuring = true
    void nextTick(showAreas)
  }
}
function showAreas() {
  measuring = false
  const areas: ShownArea[] = []
  if (nameTag.value) {
    areas.push(around([nameTag.value], NAME_SHADOW))
  }
  // In the page and not in `previewed`: the ones that fade out show too. But a hidden page never ends
  // that fade, and those of a dock that moves were on the monitor it left.
  const previews =
    document.hidden || moving.value
      ? []
      : [...(frame.value?.querySelectorAll<HTMLElement>('.previews--placed') ?? [])]
  if (previews.length > 0) {
    areas.push(around(previews, PREVIEW_ROOM))
  }
  laidOutKey = previews.find(
    (element) => !isLeaving(element) && element.dataset.key === previewKey.value,
  )?.dataset.key
  const key = JSON.stringify(areas)
  if (key === shownAreas) {
    // Fewer windows than the app before fit in the room of its previews.
    if (windowShowsAreas) {
      showLaidOut()
    }
    return
  }
  shownAreas = key
  windowShowsAreas = false
  const request = ++latestShow
  invoke('set_dock_shown', { areas })
    .then(() => {
      if (request === latestShow) {
        windowShowsAreas = true
        showLaidOut()
      }
    })
    .catch((error: unknown) => {
      console.error('the dock could not show what it has above it:', error)
    })
}
function showLaidOut() {
  if (laidOutKey !== undefined && laidOutKey === previewKey.value) {
    shownKey.value = laidOutKey
  }
}

function around(elements: HTMLElement[], room: number): ShownArea {
  const boxes = elements.map((element) => element.getBoundingClientRect())
  const left = Math.min(...boxes.map((box) => box.left)) - room
  const top = Math.min(...boxes.map((box) => box.top)) - room
  const right = Math.max(...boxes.map((box) => box.left + box.width)) + room
  const bottom = Math.max(...boxes.map((box) => box.top + box.height)) + room
  return { left, top, width: right - left, height: bottom - top }
}

// A hidden page may never hear the mouse leave, and the window would come back still showing a
// name or previews over the windows there.
function forgetHoverWhenHidden() {
  if (document.hidden) {
    forgetHover()
  }
}
function forgetHover() {
  closePreviews()
  hoveredKey.value = null
}
onMounted(() => {
  document.addEventListener('visibilitychange', forgetHoverWhenHidden)
  // Thumbnails Rust kept from before a reload of the page would show over it.
  clearPreviews()
})
onUnmounted(() => {
  document.removeEventListener('visibilitychange', forgetHoverWhenHidden)
  clearTimeout(previewTimer)
  clearTimeout(leaveTimer)
})

const startButton = useTemplateRef<HTMLElement>('startButton')

// Centred over its icon, but kept on the screen, which the window spans. One wider than the
// screen is shortened with an ellipsis.
watch(
  // The index and the size too: an app before the one under the mouse can close and move it.
  [hoveredName, hoveredKey, hovered, size],
  () => {
    const button = hoveredKey.value === START ? startButton.value : buttonAt(hovered.value)
    if (!button || !nameTag.value || !frame.value) {
      return
    }
    const bounds = frame.value.getBoundingClientRect()
    const width = nameTag.value.offsetWidth
    const centre = centreOf(button)
    const min = NAME_INSET - bounds.left
    const max = window.innerWidth - bounds.left - NAME_INSET
    nameLeft.value = centredWithin(centre, width, min, max)
  },
  { flush: 'post' },
)

// Refs collected in a v-for keep no order, so a button is looked up by position.
function buttonAt(index: number | null): HTMLElement | undefined {
  const buttons = frame.value?.querySelectorAll<HTMLElement>('[data-index]') ?? []
  return [...buttons].find((item) => item.dataset.index === String(index) && !isLeaving(item))
}

/** From the left of the frame. Where the layout has the button, even while it glides there. */
function centreOf(button: HTMLElement): number {
  const dock = button.parentElement
  return (dock?.offsetLeft ?? 0) + button.offsetLeft + button.offsetWidth / 2
}
</script>

<template>
  <div
    v-if="apps"
    ref="frame"
    class="frame"
    :class="[
      { 'frame--moving': moving, 'frame--away': !inSight },
      glass && ['frame--glass', `frame--${glass.tone}`],
    ]"
    :style="{ '--dock-glide': `${GLIDE_MS}ms` }"
  >
    <span
      v-if="hoveredName"
      ref="nameTag"
      class="dock__name"
      :style="{ left: `${nameLeft}px`, maxWidth: `calc(100vw - ${2 * NAME_INSET}px)` }"
      aria-hidden="true"
    >
      {{ hoveredName }}
    </span>
    <TransitionGroup name="dock-previews" @before-leave="markLeaving" @after-leave="measureAreas">
      <DockPreviews
        v-for="{ key, app } in previewed"
        :id="app.id"
        :key="key"
        class="dock__previews"
        :data-key="key"
        :spot="previewSpots.get(key) ?? null"
        :name="app.name"
        :icon="app.icon"
        :tone="glass?.tone ?? null"
        :current="key === previewKey"
        :ready="key === shownKey"
        @placed="measureAreas"
        @empty="closePreviews"
        @done="closePreviews"
        @pointerenter="enterPreviews"
        @pointerleave="leavePreviews"
        @pointerdown="closeFlyoutAndHiddenIcons"
      />
    </TransitionGroup>
    <TransitionGroup
      tag="nav"
      name="dock-item"
      class="dock"
      :style="style"
      aria-label="Dock"
      @before-leave="markLeaving"
      @pointerdown="closeFlyoutAndHiddenIcons"
      @pointerenter="stay"
      @pointerleave="leave"
    >
      <button
        key="start"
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
        key="start-separator"
        class="dock__separator"
        role="separator"
        aria-orientation="vertical"
      />
      <template v-for="item in items" :key="item.key">
        <span
          v-if="item.kind === 'separator'"
          class="dock__separator"
          role="separator"
          aria-orientation="vertical"
        />
        <button
          v-else
          class="dock__app"
          :class="{
            'dock__app--lifted': hovered === item.index,
            'dock__app--running': item.app.running,
          }"
          :data-index="item.index"
          type="button"
          :aria-label="item.app.name"
          @pointerenter="hoveredKey = item.key"
          @click="activate(item.app)"
          @mousedown.middle.prevent
          @auxclick.middle="launchApp(item.app.id)"
        >
          <img
            v-if="item.app.icon"
            class="dock__icon"
            :src="item.app.icon"
            alt=""
            draggable="false"
          />
          <span v-else class="dock__icon dock__tile dock__missing" aria-hidden="true">
            {{ item.app.name.charAt(0) }}
          </span>
          <span class="dock__dot" aria-hidden="true" />
        </button>
      </template>
    </TransitionGroup>
  </div>
</template>

<style scoped>
/* The dock with room at its sides for its shadow, centred at the bottom of the window like the
   band Rust reserves for it. That band holds only wallpaper, so the transparent room covers
   nothing. The strip under it is `MARGIN` in `src-tauri/src/desktop/dock.rs`. */
.frame {
  position: fixed;
  left: 50%;
  transform: translateX(-50%);
  bottom: var(--dock-margin);
  width: max-content;
  padding: 0 var(--dock-room-x);
  transition:
    opacity var(--bar-fade),
    color var(--dock-glass-fade);
}

.frame--away {
  opacity: 0;
}

/* Gone at once, and back with a fade once it is on the other monitor. */
.frame--moving {
  opacity: 0;
  transition: none;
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
}

/* What the dock is made of, apart from it because its sides glide to a new width while the dock
   already has it. */
.dock::before,
.dock::after {
  content: '';
  position: absolute;
  inset: 0 var(--dock-edge);
  z-index: -1;
  border-radius: inherit;
}

.dock::before {
  background: var(--glass-solid);
  box-shadow:
    inset 0 0 0 1px var(--glass-border),
    var(--dock-shadow);
}

/* The wallpaper behind the dock, already blurred by Rust for the window, with a tint and a sheen
   on top. The filter runs on a still image, except while one fades into the next. Laid out from
   the dock, not the window, so that the window growing does not stretch it. */
.frame--glass .dock::before {
  background: var(--backdrop) calc(-1 * var(--dock-room-x)) 0 / calc(100% + 2 * var(--dock-room-x))
    calc(100% + var(--dock-margin)) no-repeat;
  filter: saturate(var(--glass-saturation));
  transition: background-image var(--dock-glass-fade);
}

.frame--moving .dock::before {
  transition: none;
}

.frame--light .dock::before {
  box-shadow: var(--dock-light-shadow);
}

.frame--light .dock::after {
  background: var(--dock-light-sheen), var(--dock-light-tint);
  box-shadow: var(--dock-light-edge);
}

.frame--dark .dock::before {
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
}

/* An app that opens or closes, while the others make room for it or close its gap. */
.dock-item-enter-active,
.dock-item-leave-active {
  transition:
    transform var(--dock-glide) var(--motion-ease),
    opacity var(--dock-glide) var(--motion-ease);
}

.dock > .dock-item-enter-from,
.dock > .dock-item-leave-to {
  opacity: 0;
  transform: scale(0.8);
}

.dock-item-leave-active {
  position: absolute;
  margin: 0;
  pointer-events: none;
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

  .dock__name {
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
  bottom: calc(100% + var(--dock-label-gap));
}

.dock-previews-leave-active {
  pointer-events: none;
}

.dock__previews.dock-previews-leave-to {
  opacity: 0;
}

/* Above the dock there can be windows, which the page cannot blur, so the name is nearly
   opaque. It still takes the dock's tone. */
.dock__name {
  position: absolute;
  bottom: calc(100% + var(--dock-label-gap));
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
  animation: dock-fade-in var(--dock-fade) var(--motion-ease);
}

@keyframes dock-fade-in {
  from {
    opacity: 0;
  }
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
