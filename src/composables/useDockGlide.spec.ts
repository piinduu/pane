import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, shallowRef, type EffectScope } from 'vue'
import { markLeaving, useDockGlide } from './useDockGlide'
import type { Size } from './useElementSize'

interface Glide {
  item: Element
  from: string
  cancel: () => void
  onfinish: () => void
}

let scope: EffectScope
let glides: Glide[]
let element: HTMLElement

function dockOf(width: number, height = 80) {
  const size = shallowRef<Size | null>(null)
  const items = shallowRef({})
  const shown = scope.run(() => useDockGlide(shallowRef(element), size, items))!
  const dock = { size, items, shown }
  return resize(dock, width, height).then(() => dock)
}

interface Dock {
  size: { value: Size | null }
  items: { value: object }
}

/** An app that opens or closes: the page changes, and its size is reported after that. */
async function change(dock: Dock, width: number) {
  vi.spyOn(element, 'getBoundingClientRect').mockReturnValue({
    left: 0,
    width,
    height: 80,
  } as DOMRect)
  dock.items.value = {}
  await nextTick()
  await resize(dock, width)
}

async function resize({ size }: Dock, width: number, height = 80, left = 0) {
  vi.spyOn(element, 'getBoundingClientRect').mockReturnValue({ left, width, height } as DOMRect)
  if (size.value?.width !== width || size.value.height !== height) {
    size.value = { width, height }
  }
  await nextTick()
}

describe('useDockGlide', () => {
  beforeEach(() => {
    scope = effectScope()
    glides = []
    element = document.body.appendChild(document.createElement('div'))
    HTMLElement.prototype.animate = function (this: HTMLElement, frames: unknown) {
      const from = Object.values((frames as Record<string, string>[])[0]!)[0]!
      const glide = { item: this, from, cancel: vi.fn(), onfinish: () => {} }
      glides.push(glide)
      return glide as never
    }
    vi.stubGlobal('matchMedia', () => ({ matches: false }))
  })

  afterEach(() => {
    scope.stop()
    element.remove()
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
    Reflect.deleteProperty(HTMLElement.prototype, 'animate')
  })

  it('does not glide to its first size', async () => {
    const { shown } = await dockOf(600)

    expect(shown.value).toEqual({ width: 600, height: 80 })
    expect(glides).toHaveLength(0)
  })

  it('has the window show the new size at once when the dock grows', async () => {
    const dock = await dockOf(600)

    await change(dock, 656)

    expect(dock.shown.value?.width).toBe(656)
    expect(glides.map(({ from }) => from)).toEqual(['28px'])
  })

  it('has the window shrink only once the sides have come in', async () => {
    const dock = await dockOf(656)

    await change(dock, 600)
    expect(dock.shown.value?.width).toBe(656)
    expect(glides[0]!.from).toBe('-28px')

    glides[0]!.onfinish()
    expect(dock.shown.value?.width).toBe(600)
  })

  it('goes on from where the sides are when the dock changes again', async () => {
    const dock = await dockOf(600)
    await change(dock, 656)
    element.style.setProperty('--dock-edge', '10px')

    await change(dock, 712)

    expect(glides[0]!.cancel).toHaveBeenCalled()
    expect(glides[1]!.from).toBe('38px')
  })

  it('does not glide when the dock is drawn at another size', async () => {
    const dock = await dockOf(656)
    await change(dock, 600)

    await resize(dock, 450, 60)

    expect(glides[0]!.cancel).toHaveBeenCalled()
    expect(dock.shown.value).toEqual({ width: 450, height: 60 })
    expect(glides).toHaveLength(1)
  })

  it('does not glide with reduced motion', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }))
    const dock = await dockOf(656)

    await change(dock, 600)

    expect(dock.shown.value?.width).toBe(600)
    expect(glides).toHaveLength(0)
  })

  describe('items', () => {
    let lefts: Map<Element, number>

    function addItem(left: number): HTMLElement {
      const item = document.createElement('button')
      element.querySelector('nav')!.append(item)
      lefts.set(item, left)
      return item
    }

    beforeEach(() => {
      element.append(document.createElement('nav'))
      lefts = new Map()
      vi.spyOn(HTMLElement.prototype, 'offsetLeft', 'get').mockImplementation(function (
        this: HTMLElement,
      ) {
        return lefts.get(this) ?? 0
      })
    })

    it('glide from where they were', async () => {
      const item = addItem(100)
      const dock = await dockOf(600)
      await change(dock, 600)
      expect(glides).toHaveLength(0)

      lefts.set(item, 72)
      await change(dock, 600)

      expect(glides).toMatchObject([{ item, from: '28px' }])
    })

    it('go on from where they are when they move again halfway', async () => {
      const item = addItem(100)
      const dock = await dockOf(600)
      await change(dock, 600)
      item.style.setProperty('translate', '10px')

      lefts.set(item, 72)
      await change(dock, 600)

      expect(glides[0]!.from).toBe('38px')
    })

    it('do not glide when nothing moved them', async () => {
      addItem(100)
      const dock = await dockOf(600)
      await change(dock, 600)

      await change(dock, 600)

      expect(glides).toHaveLength(0)
    })

    it('do not glide in from the place of another dock size', async () => {
      const item = addItem(100)
      const dock = await dockOf(600)
      await change(dock, 600)

      lefts.set(item, 80)
      await resize(dock, 450, 60)
      await change(dock, 600)

      expect(glides).toHaveLength(0)
    })

    it('do not glide when the window spans the screen or another screen', async () => {
      addItem(100)
      const dock = await dockOf(600)
      await change(dock, 600)

      await resize(dock, 600, 80, 1280)
      dock.items.value = {}
      await nextTick()

      expect(glides).toHaveLength(0)
    })

    it('do not glide to the size of another monitor before it is reported', async () => {
      const item = addItem(100)
      const dock = await dockOf(600)
      await change(dock, 600)

      lefts.set(item, 80)
      vi.spyOn(element, 'getBoundingClientRect').mockReturnValue({
        width: 450,
        height: 60,
      } as DOMRect)
      dock.items.value = {}
      await nextTick()

      expect(glides).toHaveLength(0)
    })

    it('stay where they were while they leave', async () => {
      const item = addItem(100)
      const dock = await dockOf(600)
      await change(dock, 600)

      markLeaving(item)
      lefts.set(element.querySelector('nav')!, 28)
      await change(dock, 600)

      expect(item.style.left).toBe('72px')
      expect(glides).toHaveLength(0)
    })
  })
})
