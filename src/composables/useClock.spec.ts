import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, type EffectScope } from 'vue'
import { useClock } from './useClock'

function setVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', { value: state, configurable: true })
  document.dispatchEvent(new Event('visibilitychange'))
}

const scopes: EffectScope[] = []

function setup() {
  const scope = effectScope()
  scopes.push(scope)
  const now = scope.run(() => useClock())!
  return { now, scope }
}

describe('useClock', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.setSystemTime(new Date(2026, 11, 16, 14, 32, 40))
    setVisibility('visible')
  })

  afterEach(() => {
    scopes.splice(0).forEach((scope) => scope.stop())
    vi.useRealTimers()
  })

  it('starts with the current time', () => {
    const { now } = setup()

    expect(now.value.getMinutes()).toBe(32)
  })

  it('changes when the next minute starts, not before', () => {
    const { now } = setup()

    vi.advanceTimersByTime(19_999)
    expect(now.value.getMinutes()).toBe(32)

    vi.advanceTimersByTime(1)
    expect(now.value.getMinutes()).toBe(33)
    expect(now.value.getSeconds()).toBe(0)
  })

  it('keeps one timer running', () => {
    setup()
    vi.advanceTimersByTime(5 * 60_000)

    expect(vi.getTimerCount()).toBe(1)
  })

  it('stops while the page is hidden', () => {
    const { now } = setup()

    setVisibility('hidden')
    vi.advanceTimersByTime(5 * 60_000)

    expect(vi.getTimerCount()).toBe(0)
    expect(now.value.getMinutes()).toBe(32)
  })

  it('catches up when the page is shown again', () => {
    const { now } = setup()
    setVisibility('hidden')

    vi.setSystemTime(new Date(2026, 11, 16, 15, 10, 5))
    setVisibility('visible')

    expect(now.value.getHours()).toBe(15)
    expect(now.value.getMinutes()).toBe(10)
  })

  it('stops when its scope ends', () => {
    const { scope } = setup()

    scope.stop()

    expect(vi.getTimerCount()).toBe(0)
  })
})
