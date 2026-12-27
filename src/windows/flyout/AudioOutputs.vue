<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useId, watch } from 'vue'
import type { AudioOutput } from '@/bindings/AudioOutput'
import type { Panel } from '@/bindings/Panel'
import ControlIcon from '@/components/ControlIcon.vue'
import { useElementSize } from '@/composables/useElementSize'
import { setAudioOutput, useVolume } from '@/composables/useVolume'
import { growFlyout, onPanelShown } from './control'

const props = defineProps<{ panel: Panel }>()

const volume = useVolume()
const listId = useId()
const open = ref(false)
const list = ref<HTMLElement | null>(null)
const listSize = useElementSize(list)
const name = computed(() => volume.value?.device ?? 'Output device')
// Null while the list is unfolding and not laid out yet.
const listHeight = computed(() => (open.value ? (listSize.value?.height ?? null) : 0))

// Folded when the device goes, so the panel does not keep the room of a list it no longer shows.
watch(
  () => volume.value === null,
  (gone) => {
    if (gone) {
      open.value = false
    }
  },
)

watch(listHeight, (height) => {
  if (height !== null) {
    growFlyout(props.panel, height)
  }
})

function choose(output: AudioOutput) {
  if (!output.current) {
    setAudioOutput(output.id)
  }
}

// Showing a panel, or the same one again, starts it at its size.
let stopFolding: (() => void) | undefined
onMounted(() => {
  stopFolding = onPanelShown(() => (open.value = false))
})
onBeforeUnmount(() => {
  stopFolding?.()
  if (open.value) {
    growFlyout(props.panel, 0)
  }
})
</script>

<template>
  <div v-if="volume" class="audio-outputs">
    <button
      class="audio-outputs__current"
      :aria-label="`Output device: ${name}`"
      :aria-expanded="open"
      :aria-controls="open ? listId : undefined"
      @click="open = !open"
    >
      <span class="audio-outputs__name">{{ name }}</span>
      <span class="audio-outputs__chevron" :class="{ 'audio-outputs__chevron--open': open }">
        <ControlIcon name="chevron" />
      </span>
    </button>
    <slot />
    <div v-if="open" :id="listId" ref="list" class="audio-outputs__list">
      <button
        v-for="output in volume.outputs"
        :key="output.id"
        class="audio-outputs__output"
        :aria-pressed="output.current"
        @click="choose(output)"
      >
        <span class="audio-outputs__check">
          <ControlIcon v-if="output.current" name="check" />
        </span>
        <span class="audio-outputs__name">{{ output.name }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.audio-outputs {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.audio-outputs__current,
.audio-outputs__output {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  border: none;
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
  transition: background-color var(--motion-fast) var(--motion-ease);
}

.audio-outputs__current {
  align-self: flex-start;
  max-width: 100%;
  margin: 0 0 4px -4px;
  padding: 2px 4px;
  border-radius: var(--flyout-row-radius);
  font-size: 12px;
}

.audio-outputs__current .audio-outputs__name {
  opacity: var(--text-secondary-opacity);
}

.audio-outputs__current:hover,
.audio-outputs__output:hover {
  background: var(--control-row-hover);
}

.audio-outputs__name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.audio-outputs__chevron {
  display: grid;
  flex: none;
  font-size: 12px;
  transition: transform var(--motion-fast) var(--motion-ease);
}

.audio-outputs__chevron--open {
  transform: rotate(90deg);
}

/* Padding and not a gap above it, so that what the panel grows by is the list's own size. */
.audio-outputs__list {
  max-height: var(--audio-outputs-max-height);
  padding-top: 8px;
  overflow-y: auto;
}

.audio-outputs__output {
  width: 100%;
  height: var(--audio-output-row);
  padding: 0 8px;
  border-radius: var(--flyout-row-radius);
  font-size: 13px;
}

.audio-outputs__check {
  display: grid;
  flex: none;
  place-items: center;
  width: 16px;
  font-size: 14px;
}

.audio-outputs__current:focus-visible,
.audio-outputs__output:focus-visible {
  outline: 2px solid currentColor;
  outline-offset: -2px;
}
</style>
