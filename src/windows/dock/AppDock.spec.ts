import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import AppDock from './AppDock.vue'

describe('AppDock', () => {
  it('renders an accessible navigation landmark', () => {
    const wrapper = mount(AppDock)
    expect(wrapper.find('nav').attributes('aria-label')).toBe('Dock')
  })
})
