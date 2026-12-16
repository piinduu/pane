import { mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import AppDock from './AppDock.vue'

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

describe('AppDock', () => {
  it('renders an accessible navigation landmark', () => {
    const wrapper = mount(AppDock)
    expect(wrapper.find('nav').attributes('aria-label')).toBe('Dock')
  })

  it('closes the now playing flyout when it is clicked', async () => {
    const wrapper = mount(AppDock)

    await wrapper.get('nav').trigger('pointerdown')

    expect(invoke).toHaveBeenCalledWith('close_flyout')
  })
})
