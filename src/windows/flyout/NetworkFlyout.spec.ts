import { mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { Network } from '@/bindings/Network'
import NetworkFlyout from './NetworkFlyout.vue'

const network = ref<Network | null>(null)
const calls = vi.hoisted(() => [] as string[])
vi.mock('@/composables/useNetwork', async (original) => ({
  ...(await original<typeof import('@/composables/useNetwork')>()),
  useNetwork: () => network,
}))
vi.mock('@/composables/systemPage', () => ({
  openSystemPage: (page: string) => calls.push(`open ${page}`),
}))
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string) => {
    calls.push(command)
    return Promise.resolve()
  },
}))
vi.mock('./useWallpaperGlass', () => ({
  useWallpaperGlass: () => ({ classes: ref(['flyout-panel--glass']), style: ref({}) }),
}))

describe('NetworkFlyout', () => {
  let wrapper: VueWrapper

  beforeEach(() => {
    network.value = { kind: 'wifi', reach: 'local', name: 'Home', signal: 3 }
    calls.length = 0
    wrapper = mount(NetworkFlyout)
  })

  afterEach(() => {
    wrapper.unmount()
  })

  it('shows the connection, how far it reaches and its signal', () => {
    expect(wrapper.get('.network-flyout__name').text()).toBe('Home')
    expect(wrapper.get('.network-flyout__status').text()).toBe('Wi-Fi · No internet · 3/5 bars')
  })

  it('leaves out what a cable does not have', async () => {
    network.value = { kind: 'ethernet', reach: 'internet', name: 'Ethernet', signal: null }
    await nextTick()

    expect(wrapper.get('.network-flyout__status').text()).toBe('Connected')
  })

  it('says when nothing is connected', async () => {
    network.value = null
    await nextTick()

    expect(wrapper.get('.network-flyout__name').text()).toBe('Not connected')
  })

  it('opens the Windows page before it closes, so the page may come to the front', async () => {
    const [networks, settings] = wrapper.findAll('button')

    await networks?.trigger('click')
    await settings?.trigger('click')

    expect(calls).toEqual([
      'open availableNetworks',
      'close_flyout',
      'open networkSettings',
      'close_flyout',
    ])
  })
})
