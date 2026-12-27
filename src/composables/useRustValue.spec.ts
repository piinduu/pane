import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { flushPromises } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, type Ref } from 'vue'

describe('useRustValue', () => {
  let answer: () => unknown
  let asked: number
  let use: () => Ref<string>

  beforeEach(async () => {
    answer = () => 'current'
    asked = 0
    mockWindows('menubar-DISPLAY1')
    mockIPC(
      (cmd) => {
        if (cmd === 'current_value') {
          asked += 1
          return answer()
        }
      },
      { shouldMockEvents: true },
    )
    // The values live as long as the page, and every test is a new page.
    vi.resetModules()
    const { useRustValue } = await import('./useRustValue')
    use = () => useRustValue('value-changed', 'current_value', 'initial')
  })
  afterEach(() => clearMocks())

  it('holds the initial value until Rust answers', () => {
    expect(use().value).toBe('initial')
  })

  it('takes the current value from the command', async () => {
    const value = use()
    await flushPromises()

    expect(value.value).toBe('current')
  })

  it('follows later changes', async () => {
    const value = use()
    await flushPromises()

    await emit('value-changed', 'changed')

    expect(value.value).toBe('changed')
  })

  it('keeps a change that arrives before the command answers', async () => {
    const value = use()

    await emit('value-changed', 'changed')
    await flushPromises()

    expect(value.value).toBe('changed')
  })

  it('has the value at once for whoever comes later', async () => {
    use()
    await flushPromises()

    expect(use().value).toBe('current')
    expect(asked).toBe(1)
  })

  it('stays up to date while nobody uses it', async () => {
    const scope = effectScope()
    scope.run(use)
    await flushPromises()

    scope.stop()
    await emit('value-changed', 'changed')

    expect(use().value).toBe('changed')
  })

  it('asks again after a failure', async () => {
    const logged = vi.spyOn(console, 'error').mockImplementation(() => {})
    answer = () => Promise.reject(new Error('not yet'))
    use()
    await flushPromises()
    expect(logged).toHaveBeenCalledOnce()

    answer = () => 'current'
    const value = use()
    await flushPromises()

    expect(value.value).toBe('current')
    logged.mockRestore()
  })
})
