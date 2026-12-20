import { mount, type VueWrapper } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { Appearance } from '@/bindings/Appearance'
import type { Network } from '@/bindings/Network'
import type { Radios } from '@/bindings/Radios'
import type { Volume } from '@/bindings/Volume'
import ControlCenterFlyout from './ControlCenterFlyout.vue'

const radios = ref<Radios>({ wifi: null, bluetooth: null })
const network = ref<Network | null>(null)
const appearance = ref<Appearance | null>(null)
const volume = ref<Volume | null>(null)
const calls = vi.hoisted(() => [] as string[])
const setRadio = vi.hoisted(() => vi.fn())
const setDarkMode = vi.hoisted(() => vi.fn())

vi.mock('@/composables/useRadios', () => ({ useRadios: () => radios, setRadio }))
vi.mock('@/composables/useAppearance', () => ({ useAppearance: () => appearance, setDarkMode }))
vi.mock('@/composables/useNetwork', async (original) => ({
  ...(await original<typeof import('@/composables/useNetwork')>()),
  useNetwork: () => network,
}))
vi.mock('@/composables/useVolume', () => ({
  useVolume: () => volume,
  setVolume: vi.fn(),
  setMuted: vi.fn(),
  setAudioOutput: vi.fn(),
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
vi.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}) }))
vi.mock('./useWallpaperGlass', () => ({
  useWallpaperGlass: () => ({ classes: ref([]), style: ref({}) }),
}))

function row(wrapper: VueWrapper, name: string) {
  const found = wrapper
    .findAll('.control-center__row, .control-center__button')
    .find((button) => button.text().includes(name))
  if (!found) {
    throw new Error(`no ${name} in the control center`)
  }
  return found
}

describe('ControlCenterFlyout', () => {
  beforeEach(() => {
    radios.value = { wifi: null, bluetooth: null }
    network.value = null
    appearance.value = { dark: true, accentOnDark: '#4cc2ff', accentOnLight: '#0067c0' }
    volume.value = { level: 40, muted: false, device: 'Speakers', outputs: [] }
    calls.length = 0
    vi.clearAllMocks()
  })

  it('switches Wi-Fi and names the network it is on', async () => {
    radios.value = { wifi: 'on', bluetooth: null }
    network.value = { kind: 'wifi', reach: 'internet', name: 'Home', signal: 4 }
    const wrapper = mount(ControlCenterFlyout)
    const wifi = row(wrapper, 'Wi-Fi')

    expect(wifi.text()).toContain('Home')
    expect(wifi.attributes('aria-pressed')).toBe('true')

    await wifi.trigger('click')
    expect(setRadio).toHaveBeenCalledWith('wifi', false)
  })

  it('says when Wi-Fi is on behind another connection, on none, or off', async () => {
    radios.value = { wifi: 'on', bluetooth: null }
    network.value = { kind: 'ethernet', reach: 'internet', name: 'Ethernet', signal: null }
    const wrapper = mount(ControlCenterFlyout)
    expect(row(wrapper, 'Wi-Fi').text()).toContain('On')

    network.value = null
    await nextTick()
    expect(row(wrapper, 'Wi-Fi').text()).toContain('Not connected')

    radios.value = { wifi: 'off', bluetooth: null }
    await nextTick()
    expect(row(wrapper, 'Wi-Fi').text()).toContain('Off')

    await row(wrapper, 'Wi-Fi').trigger('click')
    expect(setRadio).toHaveBeenCalledWith('wifi', true)
  })

  it('shows the connection instead of Wi-Fi on a machine without it', async () => {
    network.value = { kind: 'ethernet', reach: 'internet', name: 'Ethernet', signal: null }
    const wrapper = mount(ControlCenterFlyout)

    expect(wrapper.text()).not.toContain('Wi-Fi')
    const connection = row(wrapper, 'Network')
    expect(connection.text()).toContain('Ethernet')
    expect(connection.attributes('aria-pressed')).toBeUndefined()
    expect(connection.find('.control-center__switch--on').exists()).toBe(false)

    await connection.trigger('click')
    expect(calls).toEqual(['open networkSettings', 'close_flyout'])
  })

  it('switches Bluetooth, and leaves it out on a machine without it', async () => {
    const wrapper = mount(ControlCenterFlyout)
    expect(wrapper.text()).not.toContain('Bluetooth')

    radios.value = { wifi: null, bluetooth: 'off' }
    await nextTick()
    const bluetooth = row(wrapper, 'Bluetooth')
    expect(bluetooth.attributes('aria-pressed')).toBe('false')

    await bluetooth.trigger('click')
    expect(setRadio).toHaveBeenCalledWith('bluetooth', true)
  })

  it('cannot switch a radio that Windows has disabled', async () => {
    radios.value = { wifi: null, bluetooth: 'disabled' }
    const wrapper = mount(ControlCenterFlyout)
    const bluetooth = row(wrapper, 'Bluetooth')

    expect(bluetooth.text()).toContain('Unavailable')
    expect(bluetooth.attributes('disabled')).toBeDefined()
  })

  it('switches dark mode', async () => {
    const wrapper = mount(ControlCenterFlyout)
    const mode = row(wrapper, 'Dark mode')

    expect(mode.attributes('aria-pressed')).toBe('true')
    await mode.trigger('click')
    expect(setDarkMode).toHaveBeenCalledWith(false)
  })

  it('waits for the appearance before dark mode can be switched', () => {
    appearance.value = null
    const wrapper = mount(ControlCenterFlyout)

    expect(row(wrapper, 'Dark mode').attributes('disabled')).toBeDefined()
  })

  it('paints what is on with the Windows accent', () => {
    const wrapper = mount(ControlCenterFlyout)
    const style = (wrapper.get('section').element as HTMLElement).style

    expect(style.getPropertyValue('--accent-on-dark')).toBe('#4cc2ff')
    expect(style.getPropertyValue('--accent-on-light')).toBe('#0067c0')
  })

  it('opens the quick settings of Windows before it closes, so they may take the focus', async () => {
    const wrapper = mount(ControlCenterFlyout)

    await row(wrapper, 'More settings').trigger('click')

    expect(calls).toEqual(['open quickSettings', 'close_flyout'])
  })

  it('lists the outputs for the control center', () => {
    const wrapper = mount(ControlCenterFlyout)

    expect(wrapper.getComponent({ name: 'AudioOutputs' }).props('panel')).toBe('controlCenter')
  })

  it('leaves the sound out without an output device', async () => {
    const wrapper = mount(ControlCenterFlyout)
    expect(wrapper.find('.control-center__sound').exists()).toBe(true)

    volume.value = null
    await nextTick()
    expect(wrapper.find('.control-center__sound').exists()).toBe(false)
  })
})
