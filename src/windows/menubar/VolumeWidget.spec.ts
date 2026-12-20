import { mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { Volume } from '@/bindings/Volume'
import VolumeWidget from './VolumeWidget.vue'

const volume = ref<Volume | null>(null)
const setVolume = vi.hoisted(() => vi.fn())
const toggleFlyout = vi.hoisted(() => vi.fn())
vi.mock('@/composables/useVolume', () => ({ useVolume: () => volume, setVolume }))
vi.mock('@/windows/flyout/control', () => ({ toggleFlyout }))

function speakers(level: number, muted = false): Volume {
  return { level, muted, device: 'Speakers', outputs: [] }
}

describe('VolumeWidget', () => {
  let wrapper: VueWrapper | undefined

  beforeEach(() => {
    volume.value = speakers(40)
    vi.clearAllMocks()
  })

  afterEach(() => {
    wrapper?.unmount()
    wrapper = undefined
  })

  it('says the volume', async () => {
    wrapper = mount(VolumeWidget)
    expect(wrapper.get('button').attributes('aria-label')).toBe('Volume 40%')

    volume.value = speakers(40, true)
    await nextTick()
    expect(wrapper.get('button').attributes('aria-label')).toBe('Volume, muted')
  })

  it('is hidden without an output device', () => {
    volume.value = null
    wrapper = mount(VolumeWidget)

    expect(wrapper.find('button').exists()).toBe(false)
  })

  it('opens the volume panel under itself', async () => {
    wrapper = mount(VolumeWidget)

    await wrapper.get('button').trigger('click')

    expect(toggleFlyout).toHaveBeenCalledWith('volume', wrapper.get('button').element)
  })

  it('keeps presses from reaching the bar, which would close the flyout', async () => {
    const parent = vi.fn()
    document.body.addEventListener('pointerdown', parent)
    try {
      wrapper = mount(VolumeWidget, { attachTo: document.body })

      await wrapper.get('button').trigger('pointerdown')

      expect(parent).not.toHaveBeenCalled()
    } finally {
      document.body.removeEventListener('pointerdown', parent)
    }
  })

  it('sets the volume the wheel asks for', async () => {
    wrapper = mount(VolumeWidget)

    await wrapper.get('button').trigger('wheel', { deltaY: -100 })
    await wrapper.get('button').trigger('wheel', { deltaY: -100 })

    expect(setVolume.mock.calls).toEqual([[42], [44]])
  })

  it('tells the wheel about changes made elsewhere', async () => {
    wrapper = mount(VolumeWidget)
    await wrapper.get('button').trigger('wheel', { deltaY: -100 })

    volume.value = speakers(20)
    await nextTick()
    await wrapper.get('button').trigger('wheel', { deltaY: -100 })

    expect(setVolume).toHaveBeenLastCalledWith(22)
  })
})
