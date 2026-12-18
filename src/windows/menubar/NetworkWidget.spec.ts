import { mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { Network } from '@/bindings/Network'
import NetworkWidget from './NetworkWidget.vue'

const network = ref<Network | null>(null)
const toggleFlyout = vi.hoisted(() => vi.fn())
vi.mock('@/composables/useNetwork', async (original) => ({
  ...(await original<typeof import('@/composables/useNetwork')>()),
  useNetwork: () => network,
}))
vi.mock('@/windows/flyout/control', () => ({ toggleFlyout }))

describe('NetworkWidget', () => {
  let wrapper: VueWrapper | undefined

  beforeEach(() => {
    network.value = { kind: 'ethernet', reach: 'internet', name: 'Ethernet', signal: null }
    vi.clearAllMocks()
  })

  afterEach(() => {
    wrapper?.unmount()
    wrapper = undefined
  })

  it('says what it is connected to', async () => {
    wrapper = mount(NetworkWidget)
    expect(wrapper.get('button').attributes('aria-label')).toBe('Ethernet, Connected')

    network.value = null
    await nextTick()
    expect(wrapper.get('button').attributes('aria-label')).toBe('Network, not connected')
  })

  it('stays in the bar while nothing is connected', () => {
    network.value = null
    wrapper = mount(NetworkWidget)

    expect(wrapper.find('button').exists()).toBe(true)
  })

  it('opens the network panel under itself', async () => {
    wrapper = mount(NetworkWidget)

    await wrapper.get('button').trigger('click')

    expect(toggleFlyout).toHaveBeenCalledWith('network', wrapper.get('button').element)
  })

  it('keeps presses from reaching the bar, which would close the flyout', async () => {
    const parent = vi.fn()
    document.body.addEventListener('pointerdown', parent)
    try {
      wrapper = mount(NetworkWidget, { attachTo: document.body })

      await wrapper.get('button').trigger('pointerdown')

      expect(parent).not.toHaveBeenCalled()
    } finally {
      document.body.removeEventListener('pointerdown', parent)
    }
  })
})
