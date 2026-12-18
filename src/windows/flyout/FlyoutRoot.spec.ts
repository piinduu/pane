import { mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, ref } from 'vue'
import type { Panel } from '@/bindings/Panel'
import FlyoutRoot from './FlyoutRoot.vue'

const panel = ref<Panel | null>(null)
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useRustValue', () => ({ useRustValue: () => panel }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('./MediaFlyout.vue', () => ({
  default: defineComponent({ render: () => h('section', { class: 'media' }) }),
}))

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

  it('shows the panel Rust asks for', () => {
    panel.value = 'media'
    wrapper = mount(FlyoutRoot)

    expect(wrapper.find('.media').exists()).toBe(true)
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
