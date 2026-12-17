import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref, shallowRef } from 'vue'
import type { DockApp } from '@/bindings/DockApp'
import type { Size } from '@/composables/useElementSize'
import AppDock from './AppDock.vue'

const apps = ref<DockApp[] | null>(null)
const size = shallowRef<Size | null>(null)
const launchApp = vi.hoisted(() => vi.fn())
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useDockApps', () => ({ useDockApps: () => apps, launchApp }))
vi.mock('@/composables/useElementSize', () => ({ useElementSize: () => size }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

const EDGE: DockApp = {
  id: 'MSEdge',
  name: 'Microsoft Edge',
  icon: 'data:image/png;base64,AAAA',
}
const TERMINAL: DockApp = {
  id: 'Microsoft.WindowsTerminal_8wekyb3d8bbwe!App',
  name: 'Terminal',
  icon: null,
}

describe('AppDock', () => {
  beforeEach(() => {
    apps.value = [EDGE, TERMINAL]
    size.value = null
    vi.clearAllMocks()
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
    expect(buttons[0]!.attributes('title')).toBe('Microsoft Edge')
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

  it('launches an app when it is clicked', async () => {
    const wrapper = mount(AppDock)

    await wrapper.findAll('button')[1]!.trigger('click')

    expect(launchApp).toHaveBeenCalledWith(TERMINAL.id)
  })

  it('closes the now playing flyout when it is clicked', async () => {
    const wrapper = mount(AppDock)

    await wrapper.get('nav').trigger('pointerdown')

    expect(invoke).toHaveBeenCalledWith('close_flyout')
  })

  it('tells Rust the size it was laid out at', async () => {
    mount(AppDock)

    size.value = { width: 112.5, height: 62 }
    await flushPromises()

    expect(invoke).toHaveBeenCalledWith('set_dock_size', { width: 112.5, height: 62 })
  })
})
