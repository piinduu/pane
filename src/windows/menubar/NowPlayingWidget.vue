<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { useTemplateRef } from 'vue'
import MediaIcon from '@/components/MediaIcon.vue'
import { sendMediaAction, useMedia } from '@/composables/useMedia'

const media = useMedia()
const root = useTemplateRef('root')

function toggleFlyout() {
  const rect = root.value?.getBoundingClientRect()
  if (!rect) {
    return
  }
  invoke('toggle_flyout', { left: rect.left, right: rect.right }).catch((error: unknown) => {
    console.error('the now playing flyout could not be opened:', error)
  })
}
</script>

<template>
  <!-- A click here must not reach the bar, which closes the flyout on any other click. -->
  <div v-if="media" ref="root" class="now-playing" @pointerdown.stop>
    <button
      class="now-playing__open"
      :aria-label="media.artist ? `${media.title}, ${media.artist}` : media.title"
      @click="toggleFlyout"
    >
      <img v-if="media.artwork" class="now-playing__cover" :src="media.artwork.url" alt="" />
      <span v-else class="now-playing__cover now-playing__cover--empty">
        <MediaIcon name="note" />
      </span>
      <span class="now-playing__text">
        {{ media.title }}
        <span v-if="media.artist" class="now-playing__artist">· {{ media.artist }}</span>
      </span>
    </button>
    <button
      v-if="media.controls.playPause"
      class="now-playing__toggle"
      :aria-label="media.playing ? 'Pause' : 'Play'"
      @click="sendMediaAction({ kind: 'playPause' })"
    >
      <MediaIcon :name="media.playing ? 'pause' : 'play'" />
    </button>
  </div>
</template>

<style scoped>
.now-playing {
  display: flex;
  align-items: center;
  gap: 2px;
  min-width: 0;
}

.now-playing button {
  display: flex;
  align-items: center;
  height: 24px;
  border: none;
  border-radius: 6px;
  background: none;
  color: inherit;
  font: inherit;
}

.now-playing button:hover {
  background: color-mix(in srgb, currentColor 12%, transparent);
}

.now-playing button:active {
  background: color-mix(in srgb, currentColor 20%, transparent);
}

.now-playing__open {
  gap: 8px;
  min-width: 0;
  max-width: 320px;
  padding: 0 8px 0 4px;
}

.now-playing__cover {
  flex: none;
  width: 18px;
  height: 18px;
  border-radius: 4px;
  object-fit: cover;
}

.now-playing__cover--empty {
  display: grid;
  place-items: center;
  background: color-mix(in srgb, currentColor 15%, transparent);
  font-size: 12px;
}

.now-playing__text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.now-playing__artist {
  opacity: 0.65;
}

.now-playing__toggle {
  justify-content: center;
  width: 24px;
  padding: 0;
  font-size: 14px;
}
</style>
