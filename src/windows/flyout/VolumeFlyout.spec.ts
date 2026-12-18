import { mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { Volume } from '@/bindings/Volume'
import VolumeFlyout from './VolumeFlyout.vue'

const volume = ref<Volume | null>(null)
const setVolume = vi.hoisted(() => vi.fn())
const setMuted = vi.hoisted(() => vi.fn())
vi.mock('@/composables/useVolume', () => ({ useVolume: () => volume, setVolume, setMuted }))

function speakers(level: number, muted = false): Volume {
  return { level, muted, device: 'Speakers (Realtek(R) Audio)' }
}

async function move(wrapper: VueWrapper, value: number, event = 'input') {
  const slider = wrapper.get('input')
  ;(slider.element as HTMLInputElement).value = String(value)
  await slider.trigger(event)
}

function shown(wrapper: VueWrapper): string {
  return wrapper.get('.volume-flyout__level').text()
}

async function report(level: number) {
  volume.value = speakers(level)
  await nextTick()
}

describe('VolumeFlyout', () => {
  let wrapper: VueWrapper

  beforeEach(() => {
    vi.useFakeTimers()
    volume.value = speakers(40)
    vi.clearAllMocks()
    wrapper = mount(VolumeFlyout)
  })

  afterEach(() => {
    wrapper.unmount()
    vi.useRealTimers()
  })

  it('shows the device and the level', () => {
    expect(wrapper.text()).toContain('Speakers (Realtek(R) Audio)')
    expect(shown(wrapper)).toBe('40')
    expect((wrapper.get('input').element as HTMLInputElement).value).toBe('40')
  })

  it('leaves the device out when it has no name', async () => {
    volume.value = { level: 40, muted: false, device: null }
    await nextTick()

    expect(wrapper.find('.volume-flyout__device').exists()).toBe(false)
  })

  it('mutes and unmutes with a button whose name stays the same', async () => {
    const mute = wrapper.get('.volume-flyout__mute')

    await mute.trigger('click')
    expect(setMuted).toHaveBeenLastCalledWith(true)

    volume.value = speakers(40, true)
    await nextTick()
    expect(mute.attributes()).toMatchObject({ 'aria-label': 'Mute', 'aria-pressed': 'true' })
    expect(wrapper.get('input').attributes('aria-valuetext')).toBe('40%, muted')

    await mute.trigger('click')
    expect(setMuted).toHaveBeenLastCalledWith(false)
  })

  it('sends at most one value per frame while dragging, the last one', async () => {
    await move(wrapper, 41)
    await move(wrapper, 42)
    await move(wrapper, 43)
    expect(setVolume).not.toHaveBeenCalled()

    vi.advanceTimersToNextFrame()

    expect(setVolume.mock.calls).toEqual([[43]])
  })

  it('follows the pointer and not the reports while dragging', async () => {
    await move(wrapper, 60)
    await report(50)

    expect(shown(wrapper)).toBe('60')
  })

  it('sends the value it is let go at straight away', async () => {
    await move(wrapper, 41)
    await move(wrapper, 70, 'change')

    expect(setVolume.mock.calls).toEqual([[70]])
    vi.advanceTimersToNextFrame()
    expect(setVolume.mock.calls).toEqual([[70]])
  })

  it('keeps the value it was let go at until it is reported', async () => {
    await move(wrapper, 70, 'change')

    await report(65)
    expect(shown(wrapper)).toBe('70')

    await report(70)
    await report(30)
    expect(shown(wrapper)).toBe('30')
  })

  it('lets go at once when the value was reported during the drag', async () => {
    await move(wrapper, 70)
    vi.advanceTimersToNextFrame()
    await report(70)
    await move(wrapper, 70, 'change')

    await report(30)

    expect(shown(wrapper)).toBe('30')
  })

  it('lets go on its own once the pointer rests, even without a change event', async () => {
    await move(wrapper, 60)
    await move(wrapper, 40)

    vi.advanceTimersByTime(1000)
    await report(20)

    expect(shown(wrapper)).toBe('20')
  })

  it('works with the keyboard, which sends input and change on each key', async () => {
    await move(wrapper, 41)
    await move(wrapper, 41, 'change')

    expect(setVolume.mock.calls).toEqual([[41]])
  })

  it('drops a drag whose device goes away', async () => {
    await move(wrapper, 60)

    volume.value = null
    await nextTick()
    vi.advanceTimersToNextFrame()
    expect(setVolume).not.toHaveBeenCalled()

    await report(25)
    expect(shown(wrapper)).toBe('25')
  })

  it('sends what is waiting and lets go when the panel is hidden', async () => {
    await move(wrapper, 60)
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden')

    document.dispatchEvent(new Event('visibilitychange'))
    await report(25)

    expect(setVolume.mock.calls).toEqual([[60]])
    expect(shown(wrapper)).toBe('25')
  })

  it('shows nothing without an output device', async () => {
    volume.value = null
    await nextTick()

    expect(wrapper.find('section').exists()).toBe(false)
  })
})
