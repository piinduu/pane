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
    class="bar-button bar-button--icon"
    :aria-label="label"
    @pointerdown.stop
    @click="toggleFlyout('network', root)"
  >
    <NetworkIcon :network="network" />
  </button>
</template>
