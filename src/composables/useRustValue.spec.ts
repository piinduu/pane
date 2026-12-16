import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { flushPromises } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { effectScope } from 'vue'
import { useRustValue } from './useRustValue'

function setup(current: string | null) {
  mockIPC((cmd) => (cmd === 'current_value' ? current : undefined), { shouldMockEvents: true })
  const scope = effectScope()
  const value = scope.run(() => useRustValue('value-changed', 'current_value', 'initial'))!
  return { value, scope }
}

describe('useRustValue', () => {
  beforeEach(() => mockWindows('menubar-DISPLAY1'))
  afterEach(() => clearMocks())

  it('holds the initial value until Rust answers', () => {
    const { value } = setup('current')

    expect(value.value).toBe('initial')
  })

  it('takes the current value from the command', async () => {
    const { value } = setup('current')
    await flushPromises()

    expect(value.value).toBe('current')
  })

  it('follows later changes', async () => {
    const { value } = setup('current')
    await flushPromises()

    await emit('value-changed', 'changed')

    expect(value.value).toBe('changed')
  })

  it('keeps a change that arrives before the command answers', async () => {
    const { value } = setup('stale')

    await emit('value-changed', 'changed')
    await flushPromises()

    expect(value.value).toBe('changed')
  })

  it('stops listening when its scope ends', async () => {
    const { value, scope } = setup('current')
    await flushPromises()

    scope.stop()
    await emit('value-changed', 'changed')

    expect(value.value).toBe('current')
  })
})
