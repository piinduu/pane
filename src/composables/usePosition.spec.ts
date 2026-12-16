import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, ref, type EffectScope } from 'vue'
import type { NowPlaying } from '@/bindings/NowPlaying'
import { usePosition } from './usePosition'

const START = 1_765_000_000_000

function track(playing: boolean, position = 10_000): NowPlaying {
  return {
    title: 'Song',
    artist: 'Artist',
    album: 'Album',
    playing,
    controls: {
      playPause: true,
      previous: true,
      next: true,
      seek: true,
      shuffle: false,
      repeat: false,
    },
    shuffle: null,
    repeat: null,
    timeline: { position, duration: 180_000, at: START, rate: 1 },
    artwork: null,
  }
}

const scopes: EffectScope[] = []

function setup(value: NowPlaying | null) {
  const media = ref(value)
  const scope = effectScope()
  scopes.push(scope)
  const position = scope.run(() => usePosition(media))!
  return { media, position, scope }
}

describe('usePosition', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.setSystemTime(START)
    Object.defineProperty(document, 'visibilityState', { value: 'visible', configurable: true })
  })

  afterEach(() => {
    scopes.splice(0).forEach((scope) => scope.stop())
    vi.useRealTimers()
  })

  it('moves forward while the track plays', () => {
    const { position } = setup(track(true))

    vi.advanceTimersByTime(3_000)

    expect(position.value).toBe(13_000)
  })

  it('ticks when the shown second changes', () => {
    const { position } = setup(track(true, 10_400))

    vi.advanceTimersByTime(599)
    expect(Math.floor(position.value / 1000)).toBe(10)

    vi.advanceTimersByTime(1)
    expect(Math.floor(position.value / 1000)).toBe(11)
  })

  it('stays put while paused, without a timer', () => {
    const { position } = setup(track(false))

    vi.advanceTimersByTime(3_000)

    expect(position.value).toBe(10_000)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('stops at the end of the track', () => {
    const { position } = setup(track(true, 179_500))

    vi.advanceTimersByTime(5_000)

    expect(position.value).toBe(180_000)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('follows a new report', () => {
    const { media, position } = setup(track(true))

    media.value = track(true, 60_000)

    expect(position.value).toBe(60_000)
  })

  it('is zero without a timeline', () => {
    const { position } = setup(null)

    expect(position.value).toBe(0)
  })

  it('stops ticking while the page is hidden', () => {
    setup(track(true))

    Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true })
    document.dispatchEvent(new Event('visibilitychange'))

    expect(vi.getTimerCount()).toBe(0)
  })
})
