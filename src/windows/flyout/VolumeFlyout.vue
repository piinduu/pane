<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import VolumeIcon from '@/components/VolumeIcon.vue'
import { setMuted, setVolume, useVolume } from '@/composables/useVolume'

// A drag can end without `change`: back where it started, or with the panel closing under it.
// So the slider also lets go once the pointer has rested this long.
const REST = 1000

const volume = useVolume()

// The slider follows the pointer, not the reports, from the first move until the report of the
// last value: reports of the values before would pull the thumb back.
const dragged = ref<number | null>(null)
let released = false
let restTimer: ReturnType<typeof setTimeout> | undefined
// One value per frame at most, the last one.
let queued: number | null = null
let frame = 0

const level = computed(() => dragged.value ?? volume.value?.level ?? 0)
const valueText = computed(() =>
  volume.value?.muted ? `${level.value}%, muted` : `${level.value}%`,
)

watch(volume, (reported) => {
  if (!reported) {
    stop()
  } else if (released && reported.level === dragged.value) {
    letGo()
  }
})

function valueOf(event: Event): number {
  return Number((event.target as HTMLInputElement).value)
}

function drag(event: Event) {
  dragged.value = valueOf(event)
  released = false
  queued = dragged.value
  if (!frame) {
    frame = requestAnimationFrame(send)
  }
  clearTimeout(restTimer)
  restTimer = setTimeout(letGo, REST)
}

function release(event: Event) {
  drag(event)
  cancelAnimationFrame(frame)
  send()
  released = true
  // A value already sent while dragging has had its report, and the watch has seen it go by.
  if (volume.value?.level === dragged.value) {
    letGo()
  }
}

function send() {
  frame = 0
  if (queued !== null) {
    setVolume(queued)
    queued = null
  }
}

function letGo() {
  clearTimeout(restTimer)
  dragged.value = null
  released = false
}

/** Sends what is waiting for a frame, which a hidden page never draws, and lets go. */
function stop() {
  cancelAnimationFrame(frame)
  if (volume.value) {
    send()
  }
  frame = 0
  queued = null
  letGo()
}

function stopWhenHidden() {
  if (document.visibilityState === 'hidden') {
    stop()
  }
}

onMounted(() => document.addEventListener('visibilitychange', stopWhenHidden))
onUnmounted(() => {
  document.removeEventListener('visibilitychange', stopWhenHidden)
  cancelAnimationFrame(frame)
  clearTimeout(restTimer)
})
</script>

<template>
  <section
    v-if="volume"
    class="volume-flyout"
    :class="{ 'volume-flyout--muted': volume.muted }"
    :style="{ '--level': level / 100 }"
    aria-label="Volume"
  >
    <p v-if="volume.device" class="volume-flyout__device">{{ volume.device }}</p>
    <div class="volume-flyout__row">
      <button
        class="volume-flyout__mute"
        aria-label="Mute"
        :aria-pressed="volume.muted"
        @click="setMuted(!volume.muted)"
      >
        <VolumeIcon :level="level" :muted="volume.muted" />
      </button>
      <input
        class="volume-flyout__slider"
        type="range"
        min="0"
        max="100"
        step="1"
        :value="level"
        aria-label="Volume"
        :aria-valuetext="valueText"
        @input="drag"
        @change="release"
      />
      <span class="volume-flyout__level">{{ level }}</span>
    </div>
  </section>
</template>

<style scoped>
/* Solid: unlike the bar, the panel can have windows behind it, which only DWM could blur. The
   window is larger than the panel; the margins hold its shadow (`--flyout-inset`). */
.volume-flyout {
  --track: color-mix(in srgb, currentColor 22%, transparent);
  --fill: currentColor;

  position: fixed;
  inset: var(--flyout-inset);
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 10px;
  padding: 14px 16px;
  border-radius: var(--flyout-radius);
  background: var(--glass-solid);
  box-shadow: var(--flyout-shadow);
}

.volume-flyout--muted {
  --fill: color-mix(in srgb, currentColor 40%, transparent);
}

.volume-flyout__device {
  margin: 0;
  overflow: hidden;
  color: var(--text-secondary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.volume-flyout__row {
  display: flex;
  align-items: center;
  gap: 10px;
}

.volume-flyout__mute {
  display: grid;
  flex: none;
  place-items: center;
  width: 32px;
  height: 32px;
  padding: 0;
  border: none;
  border-radius: 50%;
  background: none;
  color: inherit;
  font-size: 18px;
}

.volume-flyout__mute:hover {
  background: color-mix(in srgb, currentColor 12%, transparent);
}

.volume-flyout__mute:active {
  background: color-mix(in srgb, currentColor 20%, transparent);
}

.volume-flyout__slider {
  flex: 1;
  min-width: 0;
  height: 20px;
  margin: 0;
  background: transparent;
  appearance: none;
}

.volume-flyout__slider::-webkit-slider-runnable-track {
  height: 4px;
  border-radius: 2px;
  background: linear-gradient(
    to right,
    var(--fill) calc(var(--level) * 100%),
    var(--track) calc(var(--level) * 100%)
  );
}

.volume-flyout__slider::-webkit-slider-thumb {
  width: 16px;
  height: 16px;
  margin-top: -6px;
  border-radius: 50%;
  background: var(--slider-thumb);
  box-shadow: var(--slider-thumb-shadow);
  appearance: none;
}

.volume-flyout__level {
  flex: none;
  width: 3ch;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.volume-flyout__mute:focus-visible,
.volume-flyout__slider:focus-visible {
  outline: 2px solid currentColor;
  outline-offset: 2px;
}
</style>
