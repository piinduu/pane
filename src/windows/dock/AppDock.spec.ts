import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref, shallowRef } from 'vue'
import type { BackdropImage } from '@/bindings/BackdropImage'
import type { DockApp } from '@/bindings/DockApp'
import type { Size } from '@/composables/useElementSize'
import AppDock from './AppDock.vue'

const apps = ref<DockApp[] | null>(null)
const size = shallowRef<Size | null>(null)
const backdrop = ref<BackdropImage | null>(null)
const glassAllowed = ref(true)
const launchApp = vi.hoisted(() => vi.fn())
const activateApp = vi.hoisted(() => vi.fn())
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useDockApps', () => ({
  useDockApps: () => apps,
  activateApp,
  launchApp,
}))
vi.mock('@/composables/useElementSize', () => ({ useElementSize: () => size }))
vi.mock('@/composables/useBackdrop', () => ({ useBackdrop: () => backdrop }))
vi.mock('@/composables/useGlass', () => ({ useGlass: () => glassAllowed }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

const EDGE: DockApp = {
  id: 'MSEdge',
  name: 'Microsoft Edge',
  icon: 'data:image/png;base64,AAAA',
  pinned: true,
  running: false,
}
const TERMINAL: DockApp = {
  id: 'Microsoft.WindowsTerminal_8wekyb3d8bbwe!App',
  name: 'Terminal',
  icon: null,
  pinned: true,
  running: true,
}
const CODE: DockApp = {
  id: 'C:\\Program Files\\Microsoft VS Code\\Code.exe',
  name: 'Visual Studio Code',
  icon: 'data:image/png;base64,BBBB',
  pinned: false,
  running: true,
}

describe('AppDock', () => {
  beforeEach(() => {
    apps.value = [EDGE, TERMINAL]
    size.value = null
    backdrop.value = null
    glassAllowed.value = true
    vi.clearAllMocks()
    invoke.mockImplementation(() => Promise.resolve())
  })

  it('shows nothing until the apps have been read', () => {
    apps.value = null
    const wrapper = mount(AppDock)

    expect(wrapper.find('nav').exists()).toBe(false)
  })

  it('renders an accessible navigation landmark', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.get('nav').attributes('aria-label')).toBe('Dock')
  })

  it('shows every pinned app by name, in order', () => {
    const wrapper = mount(AppDock)

    const buttons = wrapper.findAll('button')
    expect(buttons.map((button) => button.attributes('aria-label'))).toEqual([
      'Microsoft Edge',
      'Terminal',
    ])
  })

  it('shows the icon of each app', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.get('img').attributes('src')).toBe(EDGE.icon)
  })

  it('shows the initial of an app without an icon', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.findAll('button')[1]!.text()).toBe('T')
  })

  it('keeps an app that is pinned twice', () => {
    apps.value = [EDGE, EDGE]
    const wrapper = mount(AppDock)

    expect(wrapper.findAll('button')).toHaveLength(2)
  })

  it('marks the apps that are running', () => {
    const wrapper = mount(AppDock)

    const buttons = wrapper.findAll('button')
    expect(buttons[0]!.classes()).not.toContain('dock__app--running')
    expect(buttons[1]!.classes()).toContain('dock__app--running')
  })

  it('shows running apps that are not pinned after a separator', () => {
    apps.value = [EDGE, TERMINAL, CODE]
    const wrapper = mount(AppDock)

    const items = wrapper.findAll('nav > *')
    expect(items.map((item) => item.attributes('role') ?? item.attributes('aria-label'))).toEqual([
      'Microsoft Edge',
      'Terminal',
      'separator',
      'Visual Studio Code',
    ])
  })

  it('has no separator when every app is pinned', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.find('[role="separator"]').exists()).toBe(false)
  })

  it('has no separator when no app is pinned', () => {
    apps.value = [CODE]
    const wrapper = mount(AppDock)

    expect(wrapper.find('[role="separator"]').exists()).toBe(false)
  })

  it('activates an app when it is clicked', async () => {
    const wrapper = mount(AppDock)

    await wrapper.findAll('button')[1]!.trigger('click')

    expect(activateApp).toHaveBeenCalledWith(TERMINAL.id)
    expect(launchApp).not.toHaveBeenCalled()
  })

  it('launches the app again on a middle click', async () => {
    apps.value = [EDGE, CODE]
    const wrapper = mount(AppDock)

    await wrapper.findAll('button')[1]!.trigger('auxclick', { button: 1 })

    expect(launchApp).toHaveBeenCalledWith(CODE.id)
    expect(activateApp).not.toHaveBeenCalled()
  })

  it('ignores other extra buttons', async () => {
    const wrapper = mount(AppDock)

    await wrapper.findAll('button')[0]!.trigger('auxclick', { button: 3 })

    expect(launchApp).not.toHaveBeenCalled()
    expect(activateApp).not.toHaveBeenCalled()
  })

  it('closes the flyout and the hidden icons when it is pressed', async () => {
    const wrapper = mount(AppDock)

    await wrapper.get('nav').trigger('pointerdown')

    expect(invoke).toHaveBeenCalledWith('close_flyout_and_hidden_icons')
  })

  it('tells Rust the size it was laid out at', async () => {
    mount(AppDock)

    size.value = { width: 112.5, height: 62 }
    await flushPromises()

    expect(invoke).toHaveBeenCalledWith('set_dock_size', { width: 112.5, height: 62 })
  })

  it('stays solid until there is a backdrop', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.classes()).not.toContain('frame--glass')
  })

  it('shows the backdrop as glass', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'dark' }
    const wrapper = mount(AppDock)

    expect(wrapper.classes()).toContain('frame--glass')
    expect(wrapper.get('nav').attributes('style')).toContain('url(data:image/bmp;base64,AAAA)')
  })

  it('takes its colours from the tone of the wallpaper', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'light' }
    const wrapper = mount(AppDock)

    expect(wrapper.classes()).toContain('frame--light')
    expect(wrapper.classes()).not.toContain('frame--dark')
  })

  it('stays solid when Windows settings turn glass off', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'dark' }
    glassAllowed.value = false
    const wrapper = mount(AppDock)

    expect(wrapper.classes()).not.toContain('frame--glass')
  })

  it('shows the name of the app under the mouse once the window has room above', async () => {
    const wrapper = mount(AppDock)

    await wrapper.findAll('button')[1]!.trigger('pointerenter')
    expect(invoke).toHaveBeenCalledWith('set_dock_overhang', { overhang: 40 })
    await flushPromises()

    expect(wrapper.get('.dock__name').text()).toBe('Terminal')
    expect(wrapper.findAll('button')[1]!.classes()).toContain('dock__app--lifted')
  })

  it('follows the mouse from one app to the next', async () => {
    const wrapper = mount(AppDock)
    const buttons = wrapper.findAll('button')

    await buttons[0]!.trigger('pointerenter')
    await flushPromises()
    await buttons[1]!.trigger('pointerenter')

    expect(wrapper.get('.dock__name').text()).toBe('Terminal')
    expect(invoke).toHaveBeenCalledTimes(1)
  })

  it('hides the name and gives the room back when the mouse leaves', async () => {
    const wrapper = mount(AppDock)
    await wrapper.findAll('button')[0]!.trigger('pointerenter')
    await flushPromises()

    await wrapper.get('nav').trigger('pointerleave')
    await flushPromises()

    expect(wrapper.find('.dock__name').exists()).toBe(false)
    expect(invoke).toHaveBeenLastCalledWith('set_dock_overhang', { overhang: 0 })
  })

  it('does not show a name if the mouse left before the window grew', async () => {
    const wrapper = mount(AppDock)

    await wrapper.findAll('button')[0]!.trigger('pointerenter')
    await wrapper.get('nav').trigger('pointerleave')
    await flushPromises()

    expect(wrapper.find('.dock__name').exists()).toBe(false)
  })

  it('lifts the icon under the mouse without waiting for Rust', async () => {
    invoke.mockImplementation(() => new Promise<void>(() => {}))
    const wrapper = mount(AppDock)

    await wrapper.findAll('button')[0]!.trigger('pointerenter')

    expect(wrapper.findAll('button')[0]!.classes()).toContain('dock__app--lifted')
    expect(wrapper.find('.dock__name').exists()).toBe(false)
  })

  it('waits for the reply to its latest request before showing a name', async () => {
    const replies: (() => void)[] = []
    invoke.mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          replies.push(resolve)
        }),
    )
    const wrapper = mount(AppDock)
    const button = wrapper.findAll('button')[0]!

    await button.trigger('pointerenter')
    await wrapper.get('nav').trigger('pointerleave')
    await button.trigger('pointerenter')
    // The replies to the first two requests: the window may be short again by now.
    replies[0]!()
    replies[1]!()
    await flushPromises()
    expect(wrapper.find('.dock__name').exists()).toBe(false)

    replies[2]!()
    await flushPromises()
    expect(wrapper.get('.dock__name').text()).toBe('Microsoft Edge')
  })

  it('gives the room back when the page is hidden with the mouse over it', async () => {
    const wrapper = mount(AppDock)
    await wrapper.findAll('button')[0]!.trigger('pointerenter')
    await flushPromises()

    Object.defineProperty(document, 'hidden', { value: true, configurable: true })
    document.dispatchEvent(new Event('visibilitychange'))
    await flushPromises()
    Object.defineProperty(document, 'hidden', { value: false, configurable: true })

    expect(wrapper.find('.dock__name').exists()).toBe(false)
    expect(invoke).toHaveBeenLastCalledWith('set_dock_overhang', { overhang: 0 })
    wrapper.unmount()
  })
})
