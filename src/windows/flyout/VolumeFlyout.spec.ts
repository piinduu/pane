import { mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { Volume } from '@/bindings/Volume'
import VolumeFlyout from './VolumeFlyout.vue'

const volume = ref<Volume | null>(null)
vi.mock('./useWallpaperGlass', () => ({
  useWallpaperGlass: () => ({ classes: ref(['flyout-panel--glass']), style: ref({}) }),
}))
vi.mock('@/composables/useVolume', () => ({
  useVolume: () => volume,
  setVolume: vi.fn(),
  setMuted: vi.fn(),
}))

describe('VolumeFlyout', () => {
  it('shows the device over the volume control', () => {
    volume.value = { level: 40, muted: false, device: 'Speakers (Realtek(R) Audio)', outputs: [] }
    const wrapper = mount(VolumeFlyout)

    expect(wrapper.get('.volume-flyout__device').text()).toBe('Speakers (Realtek(R) Audio)')
    expect(wrapper.find('input[type="range"]').exists()).toBe(true)
  })

  it('leaves the device out when it has no name', () => {
    volume.value = { level: 40, muted: false, device: null, outputs: [] }
    const wrapper = mount(VolumeFlyout)

    expect(wrapper.find('.volume-flyout__device').exists()).toBe(false)
  })

  it('shows nothing without an output device', async () => {
    volume.value = { level: 40, muted: false, device: null, outputs: [] }
    const wrapper = mount(VolumeFlyout)

    volume.value = null
    await nextTick()

    expect(wrapper.find('section').exists()).toBe(false)
  })
})
