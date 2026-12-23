import { mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import type { BarInk } from '@/bindings/BarInk'
import type { PageSettings } from '@/bindings/PageSettings'
import MenuBar from './MenuBar.vue'

const barInk = ref<BarInk | null>(null)
const glassAllowed = ref(true)
const settings = ref<PageSettings | null>(null)
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useBarInk', () => ({ useBarInk: () => barInk }))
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
    barInk.value = null
    glassAllowed.value = true
    settings.value = {
      glass: true,
      widgets: ['hidden-icons', 'music', 'network', 'volume', 'battery', 'control-center'],
    }
    invoke.mockClear()
  })

  it('starts with the Pane menu', () => {
    const wrapper = mountBar()
    const first = wrapper.get('.menubar > :first-child')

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

  it('stays solid until the wallpaper has been read', () => {
    const wrapper = mountBar()

    expect(wrapper.get('header').classes()).not.toContain('menubar--clear')
    expect(wrapper.find('.ink').exists()).toBe(false)
  })

  it('gives each end the text colour that its wallpaper needs', () => {
    barInk.value = { left: { tone: 'dark', weak: false }, right: { tone: 'light', weak: true } }
    const wrapper = mountBar()

    expect(wrapper.get('header').classes()).toContain('menubar--clear')
    for (const left of ['.pane-menu-button', '.shade--left']) {
      expect(wrapper.get(left).classes()).toContain('ink--dark')
      expect(wrapper.get(left).classes()).not.toContain('ink--weak')
    }
    for (const right of ['.menubar__status', '.shade--right']) {
      expect(wrapper.get(right).classes()).toContain('ink--light')
      expect(wrapper.get(right).classes()).toContain('ink--weak')
    }
  })

  it('stays solid when glass is off', () => {
    barInk.value = { left: { tone: 'dark', weak: false }, right: { tone: 'dark', weak: false } }
    glassAllowed.value = false
    const wrapper = mountBar()

    expect(wrapper.get('header').classes()).not.toContain('menubar--clear')
    expect(wrapper.find('.ink').exists()).toBe(false)
  })
})
