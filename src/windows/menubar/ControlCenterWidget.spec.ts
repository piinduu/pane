import { mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import ControlCenterWidget from './ControlCenterWidget.vue'

const toggleFlyout = vi.hoisted(() => vi.fn())
vi.mock('@/windows/flyout/control', () => ({ toggleFlyout }))

describe('ControlCenterWidget', () => {
  it('opens the control center under itself', async () => {
    const wrapper = mount(ControlCenterWidget)

    await wrapper.get('button').trigger('click')

    expect(wrapper.get('button').attributes('aria-label')).toBe('Control center')
    expect(toggleFlyout).toHaveBeenCalledWith('controlCenter', wrapper.get('button').element)
  })

  it('keeps presses from reaching the bar, which would close the flyout', async () => {
    const parent = vi.fn()
    document.body.addEventListener('pointerdown', parent)
    try {
      const wrapper = mount(ControlCenterWidget, { attachTo: document.body })

      await wrapper.get('button').trigger('pointerdown')

      expect(parent).not.toHaveBeenCalled()
      wrapper.unmount()
    } finally {
      document.body.removeEventListener('pointerdown', parent)
    }
  })
})
