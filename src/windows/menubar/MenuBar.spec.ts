import { mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import type { BackdropImage } from '@/bindings/BackdropImage'
import MenuBar from './MenuBar.vue'

const backdrop = ref<BackdropImage | null>(null)
vi.mock('@/composables/useBackdrop', () => ({ useBackdrop: () => backdrop }))

describe('MenuBar', () => {
  beforeEach(() => {
    backdrop.value = null
  })

  it('renders the app name', () => {
    const wrapper = mount(MenuBar)
    expect(wrapper.text()).toContain('Pane')
  })

  it('stays solid until there is a backdrop', () => {
    const wrapper = mount(MenuBar)
    expect(wrapper.get('header').classes()).not.toContain('menubar--glass')
  })

  it('shows the backdrop as glass', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'dark' }
    const header = mount(MenuBar).get('header')

    expect(header.classes()).toContain('menubar--glass')
    expect(header.attributes('style')).toContain('url(data:image/bmp;base64,AAAA)')
  })

  it('takes its colours from the tone of the wallpaper', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'light' }
    const header = mount(MenuBar).get('header')

    expect(header.classes()).toContain('menubar--light')
    expect(header.classes()).not.toContain('menubar--dark')
  })
})
