import { mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { NowPlaying } from '@/bindings/NowPlaying'
import MediaFlyout from './MediaFlyout.vue'

const media = ref<NowPlaying | null>(null)
const glassAllowed = ref(true)
const sendMediaAction = vi.hoisted(() => vi.fn())
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useMedia', () => ({ useMedia: () => media, sendMediaAction }))
vi.mock('@/composables/useGlass', () => ({ useGlass: () => glassAllowed }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

const NOW = 1_765_000_000_000

function track(overrides: Partial<NowPlaying> = {}): NowPlaying {
  return {
    title: 'Blinding Lights',
    artist: 'The Weeknd',
    album: 'After Hours',
    playing: false,
    controls: {
      playPause: true,
      previous: true,
      next: true,
      seek: true,
      shuffle: true,
      repeat: true,
    },
    shuffle: false,
    repeat: 'off',
    timeline: { position: 72_000, duration: 200_000, at: NOW, rate: 1 },
    artwork: {
      url: 'data:image/jpeg;base64,AAAA',
      backdrop: { url: 'data:image/bmp;base64,BBBB', tone: 'dark' },
      accent: 'rgb(255 80 80)',
    },
    ...overrides,
  }
}

describe('MediaFlyout', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.setSystemTime(NOW)
    media.value = track()
    glassAllowed.value = true
    vi.clearAllMocks()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('shows the title, the artist and the album', () => {
    const text = mount(MediaFlyout).text()

    expect(text).toContain('Blinding Lights')
    expect(text).toContain('The Weeknd')
    expect(text).toContain('After Hours')
  })

  it('shows the time played and the time left', () => {
    const text = mount(MediaFlyout).text()

    expect(text).toContain('1:12')
    expect(text).toContain('-2:08')
  })

  it('draws the blurred cover with its accent', () => {
    const panel = mount(MediaFlyout).get('section')

    expect(panel.classes()).toContain('flyout--dark')
    expect(panel.attributes('style')).toContain('url(data:image/bmp;base64,BBBB)')
    expect(panel.attributes('style')).toContain('--accent: rgb(255 80 80)')
  })

  it('stays solid when Windows settings turn glass off', () => {
    glassAllowed.value = false
    const panel = mount(MediaFlyout).get('section')

    expect(panel.classes()).not.toContain('flyout--glass')
  })

  it('sends the transport buttons', async () => {
    const wrapper = mount(MediaFlyout)

    await wrapper.get('[aria-label="Play"]').trigger('click')
    await wrapper.get('[aria-label="Next"]').trigger('click')
    await wrapper.get('[aria-label="Previous"]').trigger('click')

    expect(sendMediaAction.mock.calls).toEqual([
      [{ kind: 'playPause' }],
      [{ kind: 'next' }],
      [{ kind: 'previous' }],
    ])
  })

  it('disables what the app does not allow and hides the toggles it lacks', () => {
    media.value = track({
      controls: {
        playPause: true,
        previous: false,
        next: true,
        seek: false,
        shuffle: false,
        repeat: false,
      },
    })
    const wrapper = mount(MediaFlyout)

    expect(wrapper.get('[aria-label="Previous"]').attributes()).toHaveProperty('disabled')
    expect(wrapper.get('input').attributes()).toHaveProperty('disabled')
    expect(wrapper.find('[aria-label="Shuffle"]').exists()).toBe(false)
    expect(wrapper.find('[aria-label="Repeat"]').exists()).toBe(false)
  })

  it('cycles repeat through list, track and off', async () => {
    const wrapper = mount(MediaFlyout)

    await wrapper.get('[aria-label="Repeat"]').trigger('click')
    media.value = track({ repeat: 'track' })
    await nextTick()
    await wrapper.get('[aria-label="Repeat track"]').trigger('click')

    expect(sendMediaAction.mock.calls).toEqual([
      [{ kind: 'repeat', mode: 'list' }],
      [{ kind: 'repeat', mode: 'off' }],
    ])
  })

  it('turns shuffle on and off', async () => {
    const wrapper = mount(MediaFlyout)

    await wrapper.get('[aria-label="Shuffle"]').trigger('click')

    expect(sendMediaAction).toHaveBeenCalledWith({ kind: 'shuffle', on: true })
  })

  it('seeks and keeps the new position until the app reports it', async () => {
    const wrapper = mount(MediaFlyout)
    const slider = wrapper.get('input')

    await slider.setValue('150000')
    await slider.trigger('change')

    expect(sendMediaAction).toHaveBeenCalledWith({ kind: 'seek', position: 150_000 })
    expect(wrapper.text()).toContain('2:30')
  })

  it('keeps the new position through reports that are not the answer to the seek', async () => {
    const wrapper = mount(MediaFlyout)
    const slider = wrapper.get('input')
    await slider.setValue('150000')
    await slider.trigger('change')

    media.value = track({ playing: true })
    await nextTick()
    expect(wrapper.text()).toContain('2:30')

    media.value = track({
      playing: true,
      timeline: { position: 150_400, duration: 200_000, at: NOW, rate: 1 },
    })
    vi.advanceTimersByTime(2000)
    await nextTick()
    expect(wrapper.text()).toContain('2:32')
  })

  it('goes back to the reported position if the app never answers a seek', async () => {
    const wrapper = mount(MediaFlyout)
    const slider = wrapper.get('input')
    await slider.setValue('150000')
    await slider.trigger('change')

    vi.advanceTimersByTime(2000)
    await nextTick()

    expect(wrapper.text()).toContain('1:12')
  })

  it('closes with Escape', () => {
    mount(MediaFlyout, { attachTo: document.body })

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))

    expect(invoke).toHaveBeenCalledWith('close_flyout')
  })

  it('shows nothing when nothing plays', () => {
    media.value = null

    expect(mount(MediaFlyout).find('section').exists()).toBe(false)
  })
})
