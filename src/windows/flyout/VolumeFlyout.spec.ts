import { mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { Volume } from '@/bindings/Volume'
import VolumeFlyout from './VolumeFlyout.vue'

const volume = ref<Volume | null>(null)
vi.mock('./useWallpaperGlass', () => ({
  useWallpaperGlass: () => ({ classes: ref(['flyout-panel--glass']), style: ref({}) }),
}))
vi.mock('./control', () => ({ growFlyout: vi.fn(), onPanelShown: () => () => {} }))
vi.mock('@/composables/useVolume', () => ({
  useVolume: () => volume,
  setVolume: vi.fn(),
  setMuted: vi.fn(),
  setAudioOutput: vi.fn(),
}))

describe('VolumeFlyout', () => {
  beforeEach(() => {
    volume.value = { level: 40, muted: false, device: 'Speakers (Realtek(R) Audio)', outputs: [] }
    vi.clearAllMocks()
  })

  it('shows the device over the volume control', () => {
    const wrapper = mount(VolumeFlyout)

    expect(wrapper.get('.audio-outputs__current').text()).toBe('Speakers (Realtek(R) Audio)')
    expect(wrapper.find('input[type="range"]').exists()).toBe(true)
  })

  it('lists the outputs for the volume panel', () => {
    const wrapper = mount(VolumeFlyout)

    expect(wrapper.getComponent({ name: 'AudioOutputs' }).props('panel')).toBe('volume')
  })

  it('shows nothing without an output device', async () => {
    const wrapper = mount(VolumeFlyout)

    volume.value = null
    await nextTick()

    expect(wrapper.find('section').exists()).toBe(false)
  })
})
