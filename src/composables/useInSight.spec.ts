import { flushPromises } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope } from 'vue'
import { useInSight } from './useInSight'

let tell: (inSight: boolean) => void
const unlisten = vi.fn()
vi.mock('@tauri-apps/api/webviewWindow', () => ({
  getCurrentWebviewWindow: () => ({
    listen: (_event: string, callback: (event: { payload: boolean }) => void) => {
      tell = (payload) => callback({ payload })
      return Promise.resolve(unlisten)
    },
  }),
}))

describe('useInSight', () => {
  beforeEach(() => vi.clearAllMocks())

  it('starts in sight and follows what Rust says', () => {
    const inSight = effectScope().run(() => useInSight())!
    expect(inSight.value).toBe(true)

    tell(false)
    expect(inSight.value).toBe(false)

    tell(true)
    expect(inSight.value).toBe(true)
  })

  it('stops listening with its scope', async () => {
    const scope = effectScope()
    scope.run(() => useInSight())
    scope.stop()
    await flushPromises()

    expect(unlisten).toHaveBeenCalledOnce()
  })
})
