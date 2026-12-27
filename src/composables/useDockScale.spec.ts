import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { flushPromises } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope } from 'vue'

const scale = () => document.documentElement.style.getPropertyValue('--dock-scale')

async function setup(current: unknown) {
  // Rust's values live as long as the page, and every test is a new page.
  vi.resetModules()
  const { useDockScale } = await import('./useDockScale')
  mockIPC((cmd) => (cmd === 'dock_scale' ? current : undefined), { shouldMockEvents: true })
  const scope = effectScope()
  scope.run(useDockScale)
  return scope
}

describe('useDockScale', () => {
  beforeEach(() => mockWindows('dock'))
  afterEach(() => {
    clearMocks()
    document.documentElement.style.removeProperty('--dock-scale')
  })

  it('draws the dock at the size Rust says', async () => {
    await setup(0.875)
    await flushPromises()

    expect(scale()).toBe('0.875')
  })

  it('follows the dock to a monitor of another height', async () => {
    await setup(1)
    await flushPromises()

    await emit('dock-scale-changed', 0.8)

    expect(scale()).toBe('0.8')
  })

  it('keeps full size when the size is not a usable number', async () => {
    await setup(0)
    await flushPromises()

    expect(scale()).toBe('1')
  })

  it('leaves the root alone when its scope ends', async () => {
    const scope = await setup(0.875)
    await flushPromises()

    scope.stop()

    expect(scale()).toBe('')
  })
})
