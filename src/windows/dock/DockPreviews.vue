<script setup lang="ts">
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { onMounted, onUnmounted, ref, useTemplateRef, watch } from 'vue'
import type { PreviewPlace } from '@/bindings/PreviewPlace'
import type { WindowPreview } from '@/bindings/WindowPreview'
import { useElementSize, type Size } from '@/composables/useElementSize'
import {
  closeWindow,
  fitWithin,
  focusWindow,
  hidePreviews,
  listPreviews,
  PREVIEW_ROOM,
  showPreviews,
} from './previews'

const props = defineProps<{
  /** The dock app whose windows show. */
  id: string
  name: string
  icon: string | null
  tone: 'light' | 'dark' | null
  /** CSS pixels from the left of the dock. */
  left: number
  /** Whether the window shows the previews where they are laid out. */
  ready: boolean
}>()

const emit = defineEmits<{
  /** The size the previews take, or `null` once the app has no window left. */
  size: [size: Size | null]
  /** A window was brought to the front, so the previews are no longer needed. */
  done: []
}>()

/** CSS pixels a window's picture may take. */
const BOX: Size = { width: 184, height: 104 }
const PADDING = 6
const GAP = 6
const CARD_WIDTH = BOX.width + 2 * PADDING
const CLOSE_SIZE = 20

const previews = ref<WindowPreview[] | null>(null)

function fitting(list: WindowPreview[]): WindowPreview[] {
  const room = window.screen.width - 2 * (PREVIEW_ROOM + PADDING) + GAP
  return list.slice(0, Math.max(1, Math.floor(room / (CARD_WIDTH + GAP))))
}

// Only the reply to the latest request counts: an older one is about windows that have changed.
let latestRequest = 0
function read() {
  const request = ++latestRequest
  listPreviews(props.id)
    .then((list) => {
      if (request === latestRequest) {
        previews.value = fitting(list)
      }
    })
    .catch((error: unknown) => {
      console.error(`the windows of ${props.id} could not be read:`, error)
    })
}
read()

let unlisten: (() => void) | undefined
let unmounted = false
void getCurrentWebviewWindow()
  .listen('dock-windows-changed', read)
  .then((stop) => {
    if (unmounted) {
      stop()
    } else {
      unlisten = stop
    }
  })

const root = useTemplateRef<HTMLElement>('root')
const size = useElementSize(root)
watch([size, previews], ([size, previews]) => {
  if (previews?.length === 0) {
    emit('size', null)
  } else if (size) {
    emit('size', size)
  }
})

function thumbnailSize(preview: WindowPreview): Size {
  return fitWithin({ width: preview.width, height: preview.height }, BOX)
}

// Rust draws each window over its place, which moves with the window if the screen changes.
const viewport = ref(0)
function onResize() {
  viewport.value++
}
onMounted(() => window.addEventListener('resize', onResize))

watch(
  [() => props.ready, () => props.left, previews, size, viewport],
  () => {
    if (!props.ready || !previews.value || !root.value) {
      hidePreviews()
      return
    }
    const places: PreviewPlace[] = []
    for (const preview of previews.value) {
      const thumbnail = root.value.querySelector(`[data-window="${preview.window}"]`)
      if (thumbnail && !preview.minimized) {
        const { left, top, width, height } = thumbnail.getBoundingClientRect()
        places.push({ window: preview.window, left, top, width, height })
      }
    }
    showPreviews(places)
  },
  { flush: 'post' },
)

onUnmounted(() => {
  unmounted = true
  unlisten?.()
  window.removeEventListener('resize', onResize)
  hidePreviews()
})

function focus(preview: WindowPreview) {
  focusWindow(preview.window)
  emit('done')
}
</script>

<template>
  <div
    v-if="previews?.length"
    ref="root"
    class="previews"
    :class="[tone && `previews--${tone}`, { 'previews--ready': ready }]"
    :style="{
      left: `${left}px`,
      '--box-width': `${BOX.width}px`,
      '--box-height': `${BOX.height}px`,
      '--card-width': `${CARD_WIDTH}px`,
      '--card-padding': `${PADDING}px`,
      '--card-gap': `${GAP}px`,
      '--close-size': `${CLOSE_SIZE}px`,
    }"
    role="group"
    :aria-label="`Windows of ${name}`"
  >
    <div v-for="preview in previews" :key="preview.window" class="preview">
      <button class="preview__main" type="button" @click="focus(preview)">
        <span class="preview__title">{{ preview.title || name }}</span>
        <span class="preview__box">
          <span
            class="preview__thumbnail"
            :data-window="preview.window"
            :style="{
              width: `${thumbnailSize(preview).width}px`,
              height: `${thumbnailSize(preview).height}px`,
            }"
          >
            <img v-if="preview.minimized && icon" class="preview__icon" :src="icon" alt="" />
          </span>
        </span>
      </button>
      <button
        class="preview__close"
        type="button"
        :aria-label="`Close ${preview.title || name}`"
        @click="closeWindow(preview.window)"
      >
        <svg viewBox="0 0 10 10" aria-hidden="true">
          <path d="M1 1l8 8M9 1l-8 8" />
        </svg>
      </button>
    </div>
  </div>
</template>

<style scoped>
/* Hidden until the window shows them, or they would show cut off; then they fade in with the live
   windows Rust draws over them. */
.previews {
  display: flex;
  gap: var(--card-gap);
  padding: var(--card-padding);
  border-radius: var(--dock-preview-radius);
  background: var(--glass-solid);
  box-shadow:
    inset 0 0 0 1px var(--glass-border),
    var(--dock-label-shadow);
  visibility: hidden;
}

.previews--ready {
  visibility: visible;
  animation: previews-fade-in var(--dock-fade) ease-out;
}

@keyframes previews-fade-in {
  from {
    opacity: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .previews--ready {
    animation: none;
  }
}

.previews--light {
  background: var(--dock-light-label);
  box-shadow: var(--dock-light-label-edge), var(--dock-label-shadow);
}

.previews--dark {
  background: var(--dock-dark-label);
  box-shadow: var(--dock-dark-label-edge), var(--dock-label-shadow);
}

.preview {
  position: relative;
}

.preview__main {
  display: flex;
  flex-direction: column;
  gap: var(--card-padding);
  width: var(--card-width);
  padding: var(--card-padding);
  border: 0;
  border-radius: var(--dock-preview-card-radius);
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
}

.preview__main:hover,
.preview__main:focus-visible {
  background: color-mix(in srgb, currentColor var(--dock-preview-hover), transparent);
}

.preview__title {
  overflow: hidden;
  padding-right: calc(var(--close-size) + var(--card-padding));
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 12px;
  line-height: var(--close-size);
}

.preview__box {
  display: grid;
  place-items: center;
  width: var(--box-width);
  height: var(--box-height);
}

/* Windows draws the live window over this. It shows only for a minimized window, which has
   nothing on screen to draw. */
.preview__thumbnail {
  display: grid;
  place-items: center;
  background: color-mix(in srgb, currentColor var(--dock-preview-hover), transparent);
}

.preview__icon {
  width: var(--dock-icon-size);
  height: var(--dock-icon-size);
  object-fit: contain;
}

.preview__close {
  position: absolute;
  top: var(--card-padding);
  right: var(--card-padding);
  display: grid;
  place-items: center;
  width: var(--close-size);
  height: var(--close-size);
  padding: 0;
  border: 0;
  border-radius: var(--dock-preview-close-radius);
  background: none;
  color: inherit;
  opacity: 0;
}

.preview:hover .preview__close,
.preview__close:focus-visible {
  opacity: 1;
}

.preview__close:hover {
  background: var(--dock-preview-close);
  color: var(--dock-preview-close-text);
}

.preview__close svg {
  width: 10px;
  height: 10px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
}
</style>
