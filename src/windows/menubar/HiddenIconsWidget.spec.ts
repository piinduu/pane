import { mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import HiddenIconsWidget from './HiddenIconsWidget.vue'

const toggleHiddenIcons = vi.hoisted(() => vi.fn())
vi.mock('@/windows/flyout/control', () => ({ toggleHiddenIcons }))

describe('HiddenIconsWidget', () => {
  it("opens the taskbar's hidden icons under itself", async () => {
    const wrapper = mount(HiddenIconsWidget)

    await wrapper.get('button').trigger('click')

    expect(wrapper.get('button').attributes('aria-label')).toBe('Show hidden icons')
    expect(toggleHiddenIcons).toHaveBeenCalledWith(wrapper.get('button').element)
  })

  it('keeps presses from reaching the bar, which would close the hidden icons first', async () => {
    const parent = vi.fn()
    document.body.addEventListener('pointerdown', parent)
    try {
      const wrapper = mount(HiddenIconsWidget, { attachTo: document.body })

      await wrapper.get('button').trigger('pointerdown')

      expect(parent).not.toHaveBeenCalled()
      wrapper.unmount()
    } finally {
      document.body.removeEventListener('pointerdown', parent)
    }
  })
})
