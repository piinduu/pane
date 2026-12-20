import { mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { Volume } from '@/bindings/Volume'
import AudioOutputs from './AudioOutputs.vue'

const volume = ref<Volume | null>(null)
const setAudioOutput = vi.hoisted(() => vi.fn())
const growFlyout = vi.hoisted(() => vi.fn())
const panelShown = vi.hoisted(() => ({ callback: undefined as (() => void) | undefined }))
vi.mock('@/composables/useVolume', () => ({ useVolume: () => volume, setAudioOutput }))
vi.mock('./control', () => ({
  growFlyout,
  onPanelShown: (callback: () => void) => {
    panelShown.callback = callback
    return () => (panelShown.callback = undefined)
  },
}))

class FakeResizeObserver {
  static last: FakeResizeObserver | undefined
  private readonly callback: ResizeObserverCallback

  constructor(callback: ResizeObserverCallback) {
    this.callback = callback
    FakeResizeObserver.last = this
  }

  observe() {}
  disconnect() {}

  resize(height: number) {
    const entry = { borderBoxSize: [{ inlineSize: 296, blockSize: height }] }
    this.callback([entry as unknown as ResizeObserverEntry], this as unknown as ResizeObserver)
  }
}

function speakers(): Volume {
  return {
    level: 40,
    muted: false,
    device: 'Speakers (Realtek(R) Audio)',
    outputs: [
      { id: '{1}', name: 'Headphones (WH-1000XM4)', current: false },
      { id: '{2}', name: 'Speakers (Realtek(R) Audio)', current: true },
    ],
  }
}

function current(wrapper: VueWrapper) {
  return wrapper.get('.audio-outputs__current')
}

function outputs(wrapper: VueWrapper) {
  return wrapper.findAll('.audio-outputs__output')
}

async function unfoldTo(wrapper: VueWrapper, height: number) {
  await current(wrapper).trigger('click')
  FakeResizeObserver.last!.resize(height)
  await nextTick()
}

describe('AudioOutputs', () => {
  let wrapper: VueWrapper

  beforeEach(() => {
    FakeResizeObserver.last = undefined
    vi.stubGlobal('ResizeObserver', FakeResizeObserver)
    volume.value = speakers()
    vi.clearAllMocks()
    wrapper = mount(AudioOutputs, {
      props: { panel: 'volume' },
      slots: { default: '<div class="slider" />' },
    })
  })

  afterEach(() => {
    wrapper.unmount()
    vi.unstubAllGlobals()
  })

  it('names the current output, folded, above what it holds', () => {
    expect(current(wrapper).text()).toBe('Speakers (Realtek(R) Audio)')
    expect(current(wrapper).attributes('aria-label')).toBe(
      'Output device: Speakers (Realtek(R) Audio)',
    )
    expect(current(wrapper).attributes('aria-expanded')).toBe('false')
    expect(current(wrapper).attributes('aria-controls')).toBeUndefined()
    expect(wrapper.find('.slider').exists()).toBe(true)
    expect(outputs(wrapper)).toHaveLength(0)
  })

  it('names an output device it cannot name', async () => {
    volume.value = { ...speakers(), device: null }
    await nextTick()

    expect(current(wrapper).text()).toBe('Output device')
  })

  it('unfolds the outputs with the current one pressed', async () => {
    await current(wrapper).trigger('click')

    const list = wrapper.get('.audio-outputs__list')
    expect(current(wrapper).attributes('aria-expanded')).toBe('true')
    expect(current(wrapper).attributes('aria-controls')).toBe(list.attributes('id'))
    expect(outputs(wrapper).map((output) => output.text())).toEqual([
      'Headphones (WH-1000XM4)',
      'Speakers (Realtek(R) Audio)',
    ])
    expect(outputs(wrapper).map((output) => output.attributes('aria-pressed'))).toEqual([
      'false',
      'true',
    ])
  })

  it('switches to another output, and not to the current one', async () => {
    await current(wrapper).trigger('click')

    await outputs(wrapper)[0]!.trigger('click')
    await outputs(wrapper)[1]!.trigger('click')

    expect(setAudioOutput.mock.calls).toEqual([['{1}']])
  })

  it('grows its panel by the list once laid out, and back once folded', async () => {
    await current(wrapper).trigger('click')
    await nextTick()
    expect(growFlyout).not.toHaveBeenCalled()

    FakeResizeObserver.last!.resize(72)
    await nextTick()
    await current(wrapper).trigger('click')
    await nextTick()

    expect(growFlyout.mock.calls).toEqual([
      ['volume', 72],
      ['volume', 0],
    ])
  })

  it('folds whenever a panel is shown', async () => {
    await unfoldTo(wrapper, 72)

    panelShown.callback!()
    await nextTick()

    expect(outputs(wrapper)).toHaveLength(0)
    expect(growFlyout).toHaveBeenLastCalledWith('volume', 0)
  })

  it('gives its panel back its size when it goes away unfolded', async () => {
    await unfoldTo(wrapper, 72)

    volume.value = null
    await nextTick()

    expect(wrapper.find('.audio-outputs').exists()).toBe(false)
    expect(growFlyout).toHaveBeenLastCalledWith('volume', 0)
  })

  it('stops following the panels once unmounted', () => {
    wrapper.unmount()

    expect(panelShown.callback).toBeUndefined()
  })
})
