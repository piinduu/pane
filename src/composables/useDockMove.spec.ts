import { flushPromises } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope } from 'vue'
import { useDockMove } from './useDockMove'

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
let move: (run: number) => void
const unlisten = vi.fn()
vi.mock('@tauri-apps/api/webviewWindow', () => ({
  getCurrentWebviewWindow: () => ({
    listen: (_event: string, callback: (event: { payload: number }) => void) => {
      move = (payload) => callback({ payload })
      return Promise.resolve(unlisten)
    },
  }),
}))

let frames: (() => void)[] = []
async function drawFrame() {
  const due = frames
  frames = []
  due.forEach((callback) => callback())
  await flushPromises()
}

describe('useDockMove', () => {
  beforeEach(() => {
    frames = []
    vi.clearAllMocks()
    vi.stubGlobal('requestAnimationFrame', (callback: () => void) => frames.push(callback))
  })

  it('tells Rust once the dock has been laid out on the new monitor', async () => {
    const onMove = vi.fn()
    const moving = effectScope().run(() => useDockMove(onMove))!

    move(1)
    await flushPromises()
    expect(onMove).toHaveBeenCalledOnce()
    expect(moving.value).toBe(true)

    await drawFrame()
    expect(invoke).not.toHaveBeenCalled()

    await drawFrame()
    expect(invoke).toHaveBeenCalledWith('dock_arrived', { run: 1 })
    expect(moving.value).toBe(false)
  })

  it('only arrives for the last of two moves', async () => {
    const moving = effectScope().run(() => useDockMove(() => {}))!

    move(1)
    await flushPromises()
    await drawFrame()
    move(2)
    await flushPromises()
    await drawFrame()
    expect(invoke).not.toHaveBeenCalled()
    expect(moving.value).toBe(true)

    await drawFrame()
    expect(invoke).toHaveBeenCalledOnce()
    expect(invoke).toHaveBeenCalledWith('dock_arrived', { run: 2 })
    expect(moving.value).toBe(false)
  })

  it('shows the dock even if Rust does not answer', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    invoke.mockRejectedValueOnce(new Error('no'))
    const moving = effectScope().run(() => useDockMove(() => {}))!

    move(1)
    await flushPromises()
    await drawFrame()
    await drawFrame()

    expect(moving.value).toBe(false)
  })

  it('stops listening with its scope', async () => {
    const scope = effectScope()
    scope.run(() => useDockMove(() => {}))
    scope.stop()
    await flushPromises()

    expect(unlisten).toHaveBeenCalledOnce()
  })
})
