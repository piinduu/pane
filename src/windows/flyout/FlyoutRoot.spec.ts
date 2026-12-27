import { mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { h, nextTick, ref } from 'vue'
import type { Panel } from '@/bindings/Panel'
import FlyoutRoot from './FlyoutRoot.vue'

const panel = ref<Panel | null>(null)
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useRustValue', () => ({ useRustValue: () => panel }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('./MediaFlyout.vue', () => ({
  default: { render: () => h('section', { class: 'media' }) },
}))
vi.mock('./NetworkFlyout.vue', () => ({
  default: { render: () => h('section', { class: 'network' }) },
}))
vi.mock('./VolumeFlyout.vue', () => ({
  default: { render: () => h('section', { class: 'volume' }) },
}))

function setVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', { value: state, configurable: true })
  document.dispatchEvent(new Event('visibilitychange'))
}

describe('FlyoutRoot', () => {
  let wrapper: ReturnType<typeof mount> | undefined

  beforeEach(() => {
    panel.value = null
    invoke.mockClear()
  })

  afterEach(() => {
    wrapper?.unmount()
    wrapper = undefined
  })

  it('shows nothing until Rust says which panel to show', () => {
    wrapper = mount(FlyoutRoot)

    expect(wrapper.html()).not.toContain('section')
  })

  it('shows the panel Rust asks for', async () => {
    panel.value = 'media'
    wrapper = mount(FlyoutRoot)
    expect(wrapper.find('.media').exists()).toBe(true)

    panel.value = 'network'
    await nextTick()
    expect(wrapper.find('.network').exists()).toBe(true)
    expect(wrapper.find('.media').exists()).toBe(false)

    panel.value = 'volume'
    await nextTick()
    expect(wrapper.find('.volume').exists()).toBe(true)
    expect(wrapper.find('.network').exists()).toBe(false)
  })

  it('comes in when the flyout is shown, and only then', async () => {
    setVisibility('hidden')
    panel.value = 'media'
    wrapper = mount(FlyoutRoot)
    expect(wrapper.get('.media').classes()).not.toContain('flyout-panel--entering')

    setVisibility('visible')
    await nextTick()
    expect(wrapper.get('.media').classes()).toContain('flyout-panel--entering')

    await wrapper.get('.media').trigger('animationend')
    expect(wrapper.get('.media').classes()).not.toContain('flyout-panel--entering')

    panel.value = 'network'
    await nextTick()
    expect(wrapper.get('.network').classes()).not.toContain('flyout-panel--entering')
  })

  it('comes in again after closing halfway', async () => {
    setVisibility('visible')
    panel.value = 'media'
    wrapper = mount(FlyoutRoot)
    expect(wrapper.get('.media').classes()).toContain('flyout-panel--entering')

    setVisibility('hidden')
    await nextTick()
    expect(wrapper.get('.media').classes()).not.toContain('flyout-panel--entering')

    setVisibility('visible')
    await nextTick()
    expect(wrapper.get('.media').classes()).toContain('flyout-panel--entering')
  })

  it('does not come in twice when another panel takes its place halfway', async () => {
    setVisibility('visible')
    wrapper = mount(FlyoutRoot)
    panel.value = 'media'
    await nextTick()
    expect(wrapper.get('.media').classes()).toContain('flyout-panel--entering')

    panel.value = 'network'
    await nextTick()
    expect(wrapper.get('.network').classes()).not.toContain('flyout-panel--entering')
  })

  it('closes with Escape', () => {
    wrapper = mount(FlyoutRoot, { attachTo: document.body })

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))

    expect(invoke).toHaveBeenCalledWith('close_flyout')
  })

  it('stops listening for Escape once unmounted', () => {
    mount(FlyoutRoot, { attachTo: document.body }).unmount()

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))

    expect(invoke).not.toHaveBeenCalled()
  })
})
