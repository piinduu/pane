import { mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import type { BackdropImage } from '@/bindings/BackdropImage'
import type { PageSettings } from '@/bindings/PageSettings'
import MenuBar from './MenuBar.vue'

const backdrop = ref<BackdropImage | null>(null)
const glassAllowed = ref(true)
const settings = ref<PageSettings | null>(null)
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useBackdrop', () => ({ useBackdrop: () => backdrop }))
vi.mock('@/composables/useGlass', () => ({ useGlass: () => glassAllowed }))
vi.mock('@/composables/useSettings', () => ({ useSettings: () => settings }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

function mountBar() {
  return mount(MenuBar, {
    global: {
      stubs: {
        BatteryWidget: true,
        HiddenIconsWidget: true,
        MenuClock: true,
        NetworkWidget: true,
        NowPlayingWidget: true,
        ControlCenterWidget: true,
        VolumeWidget: true,
      },
    },
  })
}

describe('MenuBar', () => {
  beforeEach(() => {
    backdrop.value = null
    glassAllowed.value = true
    settings.value = {
      glass: true,
      widgets: ['hidden-icons', 'music', 'network', 'volume', 'battery', 'control-center'],
    }
    invoke.mockClear()
  })

  it('starts with the Pane menu, which keeps the name on the bar', () => {
    const wrapper = mountBar()
    const first = wrapper.get('.menubar > :first-child')

    expect(first.text()).toBe('Pane')
    expect(first.attributes('aria-label')).toBe('Pane menu')
  })

  it('shows the widgets of the settings in their order, and the clock last', () => {
    const wrapper = mountBar()
    const widgets = wrapper.findAll('.menubar__status > *')

    expect(widgets.map((widget) => widget.element.tagName.toLowerCase())).toEqual([
      'hidden-icons-widget-stub',
      'now-playing-widget-stub',
      'network-widget-stub',
      'volume-widget-stub',
      'battery-widget-stub',
      'control-center-widget-stub',
      'menu-clock-stub',
    ])
  })

  it('follows the order and the choice of widgets in the settings', () => {
    settings.value = { glass: true, widgets: ['battery', 'music'] }
    const widgets = mountBar().findAll('.menubar__status > *')

    expect(widgets.map((widget) => widget.element.tagName.toLowerCase())).toEqual([
      'battery-widget-stub',
      'now-playing-widget-stub',
      'menu-clock-stub',
    ])
  })

  it('shows only the clock until the settings arrive', () => {
    settings.value = null
    const widgets = mountBar().findAll('.menubar__status > *')

    expect(widgets.map((widget) => widget.element.tagName.toLowerCase())).toEqual([
      'menu-clock-stub',
    ])
  })

  it('closes the flyout and the hidden icons when it is pressed', async () => {
    const wrapper = mountBar()

    await wrapper.get('header').trigger('pointerdown')

    expect(invoke).toHaveBeenCalledWith('close_flyout_and_hidden_icons')
  })

  it('stays solid until there is a backdrop', () => {
    const wrapper = mountBar()
    expect(wrapper.get('header').classes()).not.toContain('menubar--glass')
  })

  it('shows the backdrop as glass', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'dark' }
    const header = mountBar().get('header')

    expect(header.classes()).toContain('menubar--glass')
    expect(header.attributes('style')).toContain('url(data:image/bmp;base64,AAAA)')
  })

  it('takes its colours from the tone of the wallpaper', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'light' }
    const header = mountBar().get('header')

    expect(header.classes()).toContain('menubar--light')
    expect(header.classes()).not.toContain('menubar--dark')
  })

  it('stays solid when Windows settings turn glass off', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'dark' }
    glassAllowed.value = false
    const header = mountBar().get('header')

    expect(header.classes()).not.toContain('menubar--glass')
  })
})
