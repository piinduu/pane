import { mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { h, nextTick, ref } from 'vue'
import type { Panel } from '@/bindings/Panel'
import FlyoutRoot from './FlyoutRoot.vue'

const panel = ref<Panel | null>(null)
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useRustValue', () => ({ useRustValue: () => panel }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
const listeners = vi.hoisted(() => new Map<string, () => void>())
vi.mock('@tauri-apps/api/event', () => ({
  listen: (event: string, callback: () => void) => {
    listeners.set(event, callback)
    return Promise.resolve(() => listeners.delete(event))
  },
}))
vi.mock('./MediaFlyout.vue', () => ({
  default: { render: () => h('section', { class: 'media' }) },
}))
vi.mock('./NetworkFlyout.vue', () => ({
  default: { render: () => h('section', { class: 'network' }) },
}))
vi.mock('./VolumeFlyout.vue', () => ({
  default: { render: () => h('section', { class: 'volume' }) },
}))

async function fire(event: string) {
  listeners.get(event)?.()
  await nextTick()
}

async function show(next: Panel) {
  panel.value = next
  await fire('flyout-panel-changed')
  await fire('flyout-opened')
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

  it('comes in when the flyout opens, and only then', async () => {
    panel.value = 'media'
    wrapper = mount(FlyoutRoot)
    expect(wrapper.get('.media').classes()).toContain('flyout-panel--entering')

    await wrapper.get('.media').trigger('animationend')
    expect(wrapper.get('.media').classes()).not.toContain('flyout-panel--entering')

    await show('network')
    expect(wrapper.get('.network').classes()).not.toContain('flyout-panel--entering')
  })

  it('does not come in twice when another panel takes its place halfway', async () => {
    panel.value = 'media'
    wrapper = mount(FlyoutRoot)

    await show('network')

    expect(wrapper.get('.network').classes()).not.toContain('flyout-panel--entering')
  })

  it('is empty while closed and comes in again, with the same panel or another', async () => {
    panel.value = 'media'
    wrapper = mount(FlyoutRoot)

    await fire('flyout-closed')
    expect(wrapper.get('.media').classes()).toContain('flyout-panel--closed')
    expect(wrapper.get('.media').classes()).not.toContain('flyout-panel--entering')

    await show('media')
    expect(wrapper.get('.media').classes()).not.toContain('flyout-panel--closed')
    expect(wrapper.get('.media').classes()).toContain('flyout-panel--entering')

    await fire('flyout-closed')
    await show('network')
    expect(wrapper.get('.network').classes()).not.toContain('flyout-panel--closed')
    expect(wrapper.get('.network').classes()).toContain('flyout-panel--entering')
  })

  it('is never left empty by a close that comes in the middle of opening', async () => {
    panel.value = 'media'
    wrapper = mount(FlyoutRoot)

    panel.value = 'network'
    await fire('flyout-panel-changed')
    await fire('flyout-closed')
    await fire('flyout-opened')

    expect(wrapper.get('.network').classes()).not.toContain('flyout-panel--closed')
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
