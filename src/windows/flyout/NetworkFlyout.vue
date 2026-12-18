<script setup lang="ts">
import { computed } from 'vue'
import type { SystemPage } from '@/bindings/SystemPage'
import NetworkIcon from '@/components/NetworkIcon.vue'
import { networkText, useNetwork } from '@/composables/useNetwork'
import { openSystemPage } from '@/composables/systemPage'
import { closeFlyout } from './control'

const network = useNetwork()
const text = computed(() => networkText(network.value))
const status = computed(() => {
  const signal = text.value.signal === null ? null : `${text.value.signal}/5 bars`
  return [text.value.kind, text.value.reach, signal].filter((part) => part !== null).join(' · ')
})

function open(page: SystemPage) {
  // In this order: the page may only come to the front while the flyout has the focus.
  openSystemPage(page)
  closeFlyout()
}
</script>

<template>
  <section class="network-flyout" aria-label="Network">
    <div class="network-flyout__connection">
      <span class="network-flyout__icon">
        <NetworkIcon :network="network" />
      </span>
      <div class="network-flyout__text">
        <p class="network-flyout__name">{{ text.name }}</p>
        <p class="network-flyout__status">{{ status }}</p>
      </div>
    </div>
    <!-- Choosing a network and typing its password is left to Windows. -->
    <div class="network-flyout__actions">
      <button class="network-flyout__button" @click="open('availableNetworks')">
        Wi-Fi networks
      </button>
      <button class="network-flyout__button" @click="open('networkSettings')">
        Network settings
      </button>
    </div>
  </section>
</template>

<style scoped>
/* Solid: unlike the bar, the panel can have windows behind it, which only DWM could blur. The
   window is larger than the panel; the margins hold its shadow (`--flyout-inset`). */
.network-flyout {
  position: fixed;
  inset: var(--flyout-inset);
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 12px;
  padding: 14px 16px;
  border-radius: var(--flyout-radius);
  background: var(--glass-solid);
  box-shadow: var(--flyout-shadow);
}

.network-flyout__connection {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.network-flyout__icon {
  display: grid;
  flex: none;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: 50%;
  background: color-mix(in srgb, currentColor 10%, transparent);
  font-size: 18px;
}

.network-flyout__text {
  min-width: 0;
}

.network-flyout__name,
.network-flyout__status {
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.network-flyout__name {
  font-size: 13px;
  font-weight: 600;
}

.network-flyout__status {
  color: var(--text-secondary);
  font-size: 12px;
}

.network-flyout__actions {
  display: flex;
  gap: 8px;
}

.network-flyout__button {
  flex: 1;
  height: 32px;
  padding: 0 10px;
  border: none;
  border-radius: 8px;
  background: color-mix(in srgb, currentColor 10%, transparent);
  color: inherit;
  font: inherit;
  font-size: 12px;
}

.network-flyout__button:hover {
  background: color-mix(in srgb, currentColor 16%, transparent);
}

.network-flyout__button:active {
  background: color-mix(in srgb, currentColor 22%, transparent);
}

.network-flyout__button:focus-visible {
  outline: 2px solid currentColor;
  outline-offset: 2px;
}
</style>
