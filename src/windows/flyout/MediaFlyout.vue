<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import type { Repeat } from '@/bindings/Repeat'
import MediaIcon from '@/components/MediaIcon.vue'
import { useGlass } from '@/composables/useGlass'
import { sendMediaAction, useMedia } from '@/composables/useMedia'
import { usePosition } from '@/composables/usePosition'
import { formatTime } from './time'

// After a seek, the app takes a moment to report the new position. Past this, it never will.
const SEEK_REPORT_TIMEOUT = 2000
// A report this close to the position asked for is the answer to the seek.
const SEEK_TOLERANCE = 1500
const NEXT_REPEAT: Record<Repeat, Repeat> = { off: 'list', list: 'track', track: 'off' }

const media = useMedia()
const glassAllowed = useGlass()
const position = usePosition(media)

const dragged = ref<number | null>(null)
const sought = ref<number | null>(null)
let seekTimer: ReturnType<typeof setTimeout> | undefined

const timeline = computed(() => media.value?.timeline ?? null)
const shown = computed(() => dragged.value ?? sought.value ?? position.value)
// Whole seconds, so that the time played and the time left always add up to the same length.
const elapsed = computed(() => Math.floor(shown.value / 1000) * 1000)
const artwork = computed(() => media.value?.artwork ?? null)
const glass = computed(() => (glassAllowed.value && artwork.value ? artwork.value : null))
const repeat = computed(() => media.value?.repeat ?? 'off')

const style = computed(() => ({
  '--progress': timeline.value ? Math.min(shown.value / timeline.value.duration, 1) : 0,
  ...(glass.value && {
    '--backdrop': `url(${glass.value.backdrop.url})`,
    '--accent': glass.value.accent,
  }),
}))

// Every change of state brings a timeline, not only the one that answers the seek.
watch(position, (reported) => {
  if (sought.value !== null && Math.abs(reported - sought.value) < SEEK_TOLERANCE) {
    sought.value = null
  }
})

function drag(event: Event) {
  dragged.value = Number((event.target as HTMLInputElement).value)
}

function seek(event: Event) {
  const value = Number((event.target as HTMLInputElement).value)
  dragged.value = null
  sought.value = value
  clearTimeout(seekTimer)
  seekTimer = setTimeout(() => {
    sought.value = null
  }, SEEK_REPORT_TIMEOUT)
  sendMediaAction({ kind: 'seek', position: value })
}

function closeOnEscape(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    invoke('close_flyout').catch((error: unknown) => {
      console.error('the now playing flyout could not be closed:', error)
    })
  }
}

onMounted(() => window.addEventListener('keydown', closeOnEscape))
onUnmounted(() => {
  window.removeEventListener('keydown', closeOnEscape)
  clearTimeout(seekTimer)
})
</script>

<template>
  <section
    v-if="media"
    class="flyout"
    :class="glass ? ['flyout--glass', `flyout--${glass.backdrop.tone}`] : []"
    :style="style"
    aria-label="Now playing"
  >
    <div class="flyout__track">
      <img v-if="artwork" class="flyout__cover" :src="artwork.url" alt="" />
      <div v-else class="flyout__cover flyout__cover--empty"><MediaIcon name="note" /></div>
      <div class="flyout__text">
        <p class="flyout__title">{{ media.title }}</p>
        <p v-if="media.artist" class="flyout__secondary">{{ media.artist }}</p>
        <p v-if="media.album" class="flyout__secondary flyout__album">{{ media.album }}</p>
      </div>
    </div>

    <div v-if="timeline" class="flyout__progress">
      <input
        class="flyout__seek"
        type="range"
        min="0"
        :max="timeline.duration"
        step="1000"
        :value="shown"
        :disabled="!media.controls.seek"
        aria-label="Position"
        :aria-valuetext="formatTime(elapsed)"
        @input="drag"
        @change="seek"
      />
      <div class="flyout__times">
        <span>{{ formatTime(elapsed) }}</span>
        <span>-{{ formatTime(timeline.duration - elapsed) }}</span>
      </div>
    </div>

    <div class="flyout__controls">
      <button
        v-if="media.controls.shuffle"
        class="flyout__button flyout__button--toggle"
        aria-label="Shuffle"
        :aria-pressed="media.shuffle === true"
        @click="sendMediaAction({ kind: 'shuffle', on: !media.shuffle })"
      >
        <MediaIcon name="shuffle" />
      </button>
      <button
        class="flyout__button"
        aria-label="Previous"
        :disabled="!media.controls.previous"
        @click="sendMediaAction({ kind: 'previous' })"
      >
        <MediaIcon name="previous" />
      </button>
      <button
        class="flyout__button flyout__button--main"
        :aria-label="media.playing ? 'Pause' : 'Play'"
        :disabled="!media.controls.playPause"
        @click="sendMediaAction({ kind: 'playPause' })"
      >
        <MediaIcon :name="media.playing ? 'pause' : 'play'" />
      </button>
      <button
        class="flyout__button"
        aria-label="Next"
        :disabled="!media.controls.next"
        @click="sendMediaAction({ kind: 'next' })"
      >
        <MediaIcon name="next" />
      </button>
      <button
        v-if="media.controls.repeat"
        class="flyout__button flyout__button--toggle"
        :aria-label="repeat === 'track' ? 'Repeat track' : 'Repeat'"
        :aria-pressed="repeat !== 'off'"
        @click="sendMediaAction({ kind: 'repeat', mode: NEXT_REPEAT[repeat] })"
      >
        <MediaIcon :name="repeat === 'track' ? 'repeat-one' : 'repeat'" />
      </button>
    </div>
  </section>
</template>

<style scoped>
/* The window is larger than the panel: the margins hold its shadow and must match the ones in
   src-tauri/src/desktop/flyout.rs. */
.flyout {
  --accent: currentColor;
  --track: color-mix(in srgb, currentColor 22%, transparent);

  position: fixed;
  inset: 4px 16px 24px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  padding: 16px;
  overflow: hidden;
  border-radius: var(--flyout-radius);
  background: var(--glass-solid);
  box-shadow: var(--flyout-shadow);
}

/* The cover blurred by Rust, stretched over the panel, with a tint on top for the text. */
.flyout--glass {
  isolation: isolate;
  background: none;
  box-shadow: var(--flyout-shadow), var(--flyout-highlight);
}

.flyout--glass::before,
.flyout--glass::after {
  content: '';
  position: absolute;
  inset: 0;
  z-index: -1;
}

.flyout--glass::before {
  background: var(--backdrop) center / cover no-repeat;
  filter: saturate(var(--glass-saturation));
}

.flyout--light {
  color: var(--glass-light-text);
}

.flyout--light::after {
  background: var(--flyout-light-tint);
}

.flyout--dark {
  color: var(--glass-dark-text);
}

.flyout--dark::after {
  background: var(--flyout-dark-tint);
}

.flyout__track {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
}

.flyout__cover {
  flex: none;
  width: 64px;
  height: 64px;
  border-radius: 10px;
  object-fit: cover;
  box-shadow: 0 4px 12px rgb(0 0 0 / 0.25);
}

.flyout__cover--empty {
  display: grid;
  place-items: center;
  background: var(--track);
  font-size: 28px;
}

.flyout__text {
  min-width: 0;
}

.flyout__text p {
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.flyout__title {
  font-size: 15px;
  font-weight: 600;
}

.flyout__secondary {
  opacity: 0.72;
}

.flyout__album {
  font-size: 12px;
  opacity: 0.55;
}

.flyout__seek {
  display: block;
  width: 100%;
  height: 12px;
  margin: 0;
  background: transparent;
  appearance: none;
}

.flyout__seek::-webkit-slider-runnable-track {
  height: 4px;
  border-radius: 2px;
  background: linear-gradient(
    to right,
    var(--accent) calc(var(--progress) * 100%),
    var(--track) calc(var(--progress) * 100%)
  );
}

.flyout__seek::-webkit-slider-thumb {
  width: 12px;
  height: 12px;
  margin-top: -4px;
  border-radius: 50%;
  background: var(--accent);
  appearance: none;
  opacity: 0;
  transition: opacity 0.15s;
}

.flyout__seek:enabled:hover::-webkit-slider-thumb,
.flyout__seek:focus-visible::-webkit-slider-thumb {
  opacity: 1;
}

.flyout__times {
  display: flex;
  justify-content: space-between;
  margin-top: 4px;
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  opacity: 0.65;
}

.flyout__controls {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
}

.flyout__button {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  padding: 0;
  border: none;
  border-radius: 50%;
  background: none;
  color: inherit;
  font-size: 20px;
}

.flyout__button:enabled:hover {
  background: color-mix(in srgb, currentColor 12%, transparent);
}

.flyout__button:enabled:active {
  background: color-mix(in srgb, currentColor 20%, transparent);
}

.flyout__button:disabled {
  opacity: 0.35;
}

.flyout__button--main {
  width: 44px;
  height: 44px;
  font-size: 26px;
}

.flyout__button--toggle {
  font-size: 17px;
  opacity: 0.55;
}

.flyout__button--toggle[aria-pressed='true'] {
  color: var(--accent);
  opacity: 1;
}

.flyout__button:focus-visible,
.flyout__seek:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}
</style>
