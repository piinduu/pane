import { mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import QuickSettingsWidget from './QuickSettingsWidget.vue'

const openSystemPage = vi.hoisted(() => vi.fn())
vi.mock('@/composables/systemPage', () => ({ openSystemPage }))

describe('QuickSettingsWidget', () => {
  it('opens the Windows quick settings', async () => {
    const wrapper = mount(QuickSettingsWidget)

    await wrapper.get('button').trigger('click')

    expect(wrapper.get('button').attributes('aria-label')).toBe('Quick settings')
    expect(openSystemPage).toHaveBeenCalledWith('quickSettings')
  })
})
