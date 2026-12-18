<script setup lang="ts">
import { computed, useTemplateRef } from 'vue'
import NetworkIcon from '@/components/NetworkIcon.vue'
import { networkLabel, useNetwork } from '@/composables/useNetwork'
import { toggleFlyout } from '@/windows/flyout/control'

const network = useNetwork()
const root = useTemplateRef('root')
const label = computed(() => networkLabel(network.value))
</script>

<template>
  <!-- A press here must not reach the bar, which closes the flyout on any other press. -->
  <button
    ref="root"
    class="network"
    :aria-label="label"
    @pointerdown.stop
    @click="toggleFlyout('network', root)"
  >
    <NetworkIcon :network="network" />
  </button>
</template>

<style scoped>
.network {
  display: grid;
  place-items: center;
  width: 28px;
  height: 24px;
  padding: 0;
  border: none;
  border-radius: 6px;
  background: none;
  color: inherit;
  font-size: 16px;
}

.network:hover {
  background: color-mix(in srgb, currentColor 12%, transparent);
}

.network:active {
  background: color-mix(in srgb, currentColor 20%, transparent);
}
</style>
