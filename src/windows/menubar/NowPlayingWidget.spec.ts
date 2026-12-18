import { mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import type { NowPlaying } from '@/bindings/NowPlaying'
import NowPlayingWidget from './NowPlayingWidget.vue'

const media = ref<NowPlaying | null>(null)
const sendMediaAction = vi.hoisted(() => vi.fn())
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useMedia', () => ({ useMedia: () => media, sendMediaAction }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

function track(overrides: Partial<NowPlaying> = {}): NowPlaying {
  return {
    title: 'Blinding Lights',
    artist: 'The Weeknd',
    album: 'After Hours',
    playing: true,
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
    timeline: null,
    artwork: null,
    ...overrides,
  }
}

describe('NowPlayingWidget', () => {
  beforeEach(() => {
    media.value = null
    vi.clearAllMocks()
  })

  it('shows nothing when nothing plays', () => {
    const wrapper = mount(NowPlayingWidget)

    expect(wrapper.find('.now-playing').exists()).toBe(false)
  })

  it('shows the title and the artist', () => {
    media.value = track()
    const wrapper = mount(NowPlayingWidget)

    expect(wrapper.text()).toContain('Blinding Lights')
    expect(wrapper.text()).toContain('The Weeknd')
  })

  it('shows the cover when there is one', () => {
    media.value = track({
      artwork: {
        url: 'data:image/jpeg;base64,AAAA',
        backdrop: { url: 'data:image/bmp;base64,AAAA', tone: 'dark' },
        accent: 'rgb(255 0 0)',
      },
    })
    const wrapper = mount(NowPlayingWidget)

    expect(wrapper.get('img').attributes('src')).toBe('data:image/jpeg;base64,AAAA')
  })

  it('pauses and plays', async () => {
    media.value = track()
    const wrapper = mount(NowPlayingWidget)

    await wrapper.get('[aria-label="Pause"]').trigger('click')

    expect(sendMediaAction).toHaveBeenCalledWith({ kind: 'playPause' })
  })

  it('hides play and pause when the app does not take them', () => {
    media.value = track({ controls: { ...track().controls, playPause: false } })
    const wrapper = mount(NowPlayingWidget)

    expect(wrapper.find('.now-playing__toggle').exists()).toBe(false)
  })

  it('opens the flyout under itself', async () => {
    media.value = track()
    const wrapper = mount(NowPlayingWidget)

    await wrapper.get('.now-playing__open').trigger('click')

    expect(invoke).toHaveBeenCalledWith(
      'toggle_flyout',
      expect.objectContaining({ panel: 'media', left: 0 }),
    )
  })
})
