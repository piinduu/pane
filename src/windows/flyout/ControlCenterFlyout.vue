<script setup lang="ts">
import { computed } from 'vue'
import type { RadioKind } from '@/bindings/RadioKind'
import type { RadioPower } from '@/bindings/RadioPower'
import ControlIcon from '@/components/ControlIcon.vue'
import NetworkIcon from '@/components/NetworkIcon.vue'
import VolumeControl from '@/components/VolumeControl.vue'
import { setDarkMode, useAppearance } from '@/composables/useAppearance'
import { networkText, useNetwork } from '@/composables/useNetwork'
import { setRadio, useRadios } from '@/composables/useRadios'
import { useVolume } from '@/composables/useVolume'
import AudioOutputs from './AudioOutputs.vue'
import { openFromFlyout } from './control'
import { useWallpaperGlass } from './useWallpaperGlass'

const POWER: Record<RadioPower, string> = { on: 'On', off: 'Off', disabled: 'Unavailable' }

const radios = useRadios()
const network = useNetwork()
const appearance = useAppearance()
const volume = useVolume()
const glass = useWallpaperGlass()

const style = computed(() => ({
  ...glass.style.value,
  ...(appearance.value && {
    '--accent-on-dark': appearance.value.accentOnDark,
    '--accent-on-light': appearance.value.accentOnLight,
  }),
}))

const wifiStatus = computed(() => {
  const power = radios.value.wifi
  if (power !== 'on') {
    return power ? POWER[power] : ''
  }
  if (network.value?.kind === 'wifi') {
    return networkText(network.value).name
  }
  // Windows shows one connection: with a cable as well, the Wi-Fi may be connected behind it.
  return network.value ? 'On' : 'Not connected'
})
const bluetoothStatus = computed(() =>
  radios.value.bluetooth ? POWER[radios.value.bluetooth] : '',
)

function toggle(kind: RadioKind) {
  const power = radios.value[kind]
  if (power === 'on' || power === 'off') {
    setRadio(kind, power === 'off')
  }
}
</script>

<template>
  <section
    class="control-center flyout-panel"
    :class="glass.classes.value"
    :style="style"
    aria-label="Control center"
  >
    <div class="control-center__tile control-center__connections">
      <button
        v-if="radios.wifi"
        class="control-center__row"
        :aria-pressed="radios.wifi === 'on'"
        :disabled="radios.wifi === 'disabled'"
        @click="toggle('wifi')"
      >
        <span
          class="control-center__switch"
          :class="{ 'control-center__switch--on': radios.wifi === 'on' }"
        >
          <ControlIcon name="wifi" />
        </span>
        <span class="control-center__text">
          <span class="control-center__name">Wi-Fi</span>
          <span class="control-center__status">{{ wifiStatus }}</span>
        </span>
      </button>
      <!-- Without Wi-Fi there is nothing to switch: the cable, or whatever connects, is shown. -->
      <button v-else class="control-center__row" @click="openFromFlyout('networkSettings')">
        <span class="control-center__switch">
          <NetworkIcon :network="network" />
        </span>
        <span class="control-center__text">
          <span class="control-center__name">Network</span>
          <span class="control-center__status">{{ networkText(network).name }}</span>
        </span>
      </button>
      <button
        v-if="radios.bluetooth"
        class="control-center__row"
        :aria-pressed="radios.bluetooth === 'on'"
        :disabled="radios.bluetooth === 'disabled'"
        @click="toggle('bluetooth')"
      >
        <span
          class="control-center__switch"
          :class="{ 'control-center__switch--on': radios.bluetooth === 'on' }"
        >
          <ControlIcon name="bluetooth" />
        </span>
        <span class="control-center__text">
          <span class="control-center__name">Bluetooth</span>
          <span class="control-center__status">{{ bluetoothStatus }}</span>
        </span>
      </button>
    </div>

    <button
      class="control-center__tile control-center__button"
      :aria-pressed="appearance?.dark ?? false"
      :disabled="!appearance"
      @click="appearance && setDarkMode(!appearance.dark)"
    >
      <span
        class="control-center__switch"
        :class="{ 'control-center__switch--on': appearance?.dark }"
      >
        <ControlIcon name="moon" />
      </span>
      <span class="control-center__name">Dark mode</span>
    </button>

    <!-- What has no public API (airplane mode, night light, focus...) stays in Windows' quick
         settings. -->
    <button
      class="control-center__tile control-center__button"
      @click="openFromFlyout('quickSettings')"
    >
      <span class="control-center__switch">
        <ControlIcon name="more" />
      </span>
      <span class="control-center__name">More settings</span>
    </button>

    <div
      v-if="volume"
      class="control-center__tile control-center__sound"
      role="group"
      aria-label="Sound"
    >
      <AudioOutputs panel="controlCenter">
        <VolumeControl />
      </AudioOutputs>
    </div>
  </section>
</template>

<style scoped>
/* What is on takes the Windows accent: its light variant with dark marks on dark surfaces and
   its dark variant with light marks on light ones, as WinUI does. */
.control-center {
  --accent-fill: var(--accent-on-light);
  --on-accent: var(--text-on-accent-light);

  display: grid;
  grid-template-rows: var(--control-row) var(--control-row) auto;
  grid-template-columns: 1fr 1fr;
  gap: var(--control-gap);
  align-content: start;
  padding: var(--control-gap);
}

@media (prefers-color-scheme: dark) {
  .control-center {
    --accent-fill: var(--accent-on-dark);
    --on-accent: var(--text-on-accent-dark);
  }
}

.control-center.flyout-panel--light {
  --accent-fill: var(--accent-on-light);
  --on-accent: var(--text-on-accent-light);
}

.control-center.flyout-panel--dark {
  --accent-fill: var(--accent-on-dark);
  --on-accent: var(--text-on-accent-dark);
}

.control-center__tile {
  min-width: 0;
  border-radius: var(--control-tile-radius);
  background: var(--control-tile);
}

.control-center__connections {
  display: flex;
  grid-row: span 2;
  flex-direction: column;
  justify-content: center;
  gap: 2px;
  padding: 6px;
}

.control-center__row,
.control-center__button {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  border: none;
  color: inherit;
  font: inherit;
  text-align: left;
  transition: background-color var(--motion-fast) var(--motion-ease);
}

.control-center__row {
  padding: 6px;
  border-radius: calc(var(--control-tile-radius) - 6px);
  background: none;
}

.control-center__button {
  padding: 0 12px;
}

.control-center__row:hover {
  background: var(--control-row-hover);
}

.control-center__button:hover {
  background: var(--control-tile-hover);
}

.control-center__row:disabled,
.control-center__button:disabled {
  opacity: var(--disabled-opacity);
}

.control-center__switch {
  display: grid;
  flex: none;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: 50%;
  background: var(--control-tile);
  font-size: 16px;
  transition:
    background-color var(--motion-fast) var(--motion-ease),
    color var(--motion-fast) var(--motion-ease);
}

.control-center__switch--on {
  background: var(--accent-fill);
  color: var(--on-accent);
}

.control-center__text {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.control-center__name,
.control-center__status {
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.control-center__name {
  font-size: 13px;
  font-weight: 600;
}

.control-center__status {
  font-size: 12px;
  opacity: var(--text-secondary-opacity);
}

/* A tile has room for two lines, and its name is all it says. */
.control-center__button .control-center__name {
  line-height: 1.25;
  white-space: normal;
}

.control-center__sound {
  --volume-fill: var(--accent-fill);

  display: flex;
  grid-column: 1 / -1;
  flex-direction: column;
  gap: 4px;
  padding: 10px 10px 6px 12px;
}

.control-center__row:focus-visible,
.control-center__button:focus-visible {
  outline: 2px solid currentColor;
  outline-offset: -2px;
}
</style>
