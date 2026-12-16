<script setup lang="ts">
import MediaIcon from '@/components/MediaIcon.vue'
import { sendMediaAction, useMedia } from '@/composables/useMedia'

const media = useMedia()
</script>

<template>
  <div v-if="media" class="now-playing">
    <span class="now-playing__track">
      <img v-if="media.artwork" class="now-playing__cover" :src="media.artwork.url" alt="" />
      <span v-else class="now-playing__cover now-playing__cover--empty">
        <MediaIcon name="note" />
      </span>
      <span class="now-playing__text">
        {{ media.title }}
        <span v-if="media.artist" class="now-playing__artist">· {{ media.artist }}</span>
      </span>
    </span>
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

.now-playing__track {
  display: flex;
  align-items: center;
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
