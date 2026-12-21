import { mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import PaneIcon from '@/components/PaneIcon.vue'
import PaneMenuButton from './PaneMenuButton.vue'

const toggleFlyout = vi.hoisted(() => vi.fn())
vi.mock('@/windows/flyout/control', () => ({ toggleFlyout }))

describe('PaneMenuButton', () => {
  it('shows the Pane icon and opens the Pane menu under itself', async () => {
    const wrapper = mount(PaneMenuButton)

    await wrapper.get('button').trigger('click')

    expect(wrapper.findComponent(PaneIcon).exists()).toBe(true)
    expect(wrapper.get('button').attributes('aria-label')).toBe('Pane menu')
    expect(toggleFlyout).toHaveBeenCalledWith('pane', wrapper.get('button').element)
  })

  it('keeps presses from reaching the bar, which would close the flyout', async () => {
    const parent = vi.fn()
    document.body.addEventListener('pointerdown', parent)
    try {
      const wrapper = mount(PaneMenuButton, { attachTo: document.body })

      await wrapper.get('button').trigger('pointerdown')

      expect(parent).not.toHaveBeenCalled()
      wrapper.unmount()
    } finally {
      document.body.removeEventListener('pointerdown', parent)
    }
  })
})
