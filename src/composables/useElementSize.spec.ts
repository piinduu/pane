import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, shallowRef } from 'vue'
import { useElementSize } from './useElementSize'

type Callback = (entries: Partial<ResizeObserverEntry>[]) => void

class FakeResizeObserver {
  static last: FakeResizeObserver | undefined
  observed: Element[] = []
  disconnected = false

  constructor(readonly callback: Callback) {
    FakeResizeObserver.last = this
  }

  observe(element: Element) {
    this.observed.push(element)
  }

  disconnect() {
    this.disconnected = true
  }

  resize(width: number, height: number) {
    this.callback([{ borderBoxSize: [{ inlineSize: width, blockSize: height }] }])
  }
}

function setup(element: HTMLElement | null) {
  const target = shallowRef(element)
  const scope = effectScope()
  const size = scope.run(() => useElementSize(target))!
  return { target, size, scope }
}

describe('useElementSize', () => {
  beforeEach(() => {
    FakeResizeObserver.last = undefined
    vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  })
  afterEach(() => vi.unstubAllGlobals())

  it('is null while there is no element', () => {
    const { size } = setup(null)

    expect(size.value).toBeNull()
    expect(FakeResizeObserver.last).toBeUndefined()
  })

  it('follows the border-box size of the element', () => {
    const element = document.createElement('div')
    const { size } = setup(element)

    FakeResizeObserver.last!.resize(120, 62)

    expect(FakeResizeObserver.last!.observed).toEqual([element])
    expect(size.value).toEqual({ width: 120, height: 62 })
  })

  it('starts again when the element is replaced', async () => {
    const { target, size } = setup(document.createElement('div'))
    const first = FakeResizeObserver.last!
    first.resize(120, 62)

    target.value = document.createElement('div')
    await nextTick()

    expect(first.disconnected).toBe(true)
    expect(FakeResizeObserver.last).not.toBe(first)
    expect(size.value).toBeNull()
  })

  it('stops observing when its scope ends', () => {
    const { scope } = setup(document.createElement('div'))

    scope.stop()

    expect(FakeResizeObserver.last!.disconnected).toBe(true)
  })
})
