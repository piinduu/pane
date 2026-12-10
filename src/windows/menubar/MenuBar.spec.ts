import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import MenuBar from './MenuBar.vue'

describe('MenuBar', () => {
  it('renders the app name', () => {
    const wrapper = mount(MenuBar)
    expect(wrapper.text()).toContain('Pane')
  })
})
