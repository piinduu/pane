<script setup lang="ts">
import { useTemplateRef } from 'vue'
import HiddenIconsIcon from '@/components/HiddenIconsIcon.vue'
import { toggleHiddenIcons } from '@/windows/flyout/control'

const root = useTemplateRef('root')
</script>

<template>
  <!-- A press on the bar closes the hidden icons, and this click would then open them again. -->
  <button
    ref="root"
    class="bar-button bar-button--icon"
    aria-label="Show hidden icons"
    @pointerdown.stop
    @click="toggleHiddenIcons(root)"
  >
    <HiddenIconsIcon />
  </button>
</template>
