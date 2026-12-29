import { mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import type { BarInk } from '@/bindings/BarInk'
import type { PageSettings } from '@/bindings/PageSettings'
import MenuBar from './MenuBar.vue'

const barInk = ref<BarInk | null>(null)
const glassAllowed = ref(true)
const settings = ref<PageSettings | null>(null)
const inSight = ref(true)
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useBarInk', () => ({ useBarInk: () => barInk }))
vi.mock('@/composables/useGlass', () => ({ useGlass: () => glassAllowed }))
vi.mock('@/composables/useInSight', () => ({ useInSight: () => inSight }))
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
    inSight.value = true
    invoke.mockClear()
  })

  it('fades out for a fullscreen app and comes back after it', async () => {
    const wrapper = mountBar()

    inSight.value = false
    await nextTick()
    expect(wrapper.classes()).toContain('menubar--away')

    inSight.value = true
    await nextTick()
    expect(wrapper.classes()).not.toContain('menubar--away')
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
    const left = wrapper.get('.pane-menu-button').classes()
    expect(left).toContain('ink--dark')
    expect(left).not.toContain('ink--weak')
    const right = wrapper.get('.menubar__status').classes()
    expect(right).toContain('ink--light')
    expect(right).toContain('ink--weak')
  })

  it('stays solid when glass is off', () => {
    barInk.value = { left: { tone: 'dark', weak: false }, right: { tone: 'dark', weak: false } }
    glassAllowed.value = false
    const wrapper = mountBar()

    expect(wrapper.get('header').classes()).not.toContain('menubar--clear')
    expect(wrapper.find('.ink').exists()).toBe(false)
  })
})
