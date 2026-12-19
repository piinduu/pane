import { mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick, ref } from 'vue'
import type { BackdropImage } from '@/bindings/BackdropImage'
import { useWallpaperGlass, type WallpaperGlass } from './useWallpaperGlass'

const backdrop = ref<BackdropImage | null>(null)
const allowed = ref(true)
vi.mock('@/composables/useBackdrop', () => ({ useBackdrop: () => backdrop }))
vi.mock('@/composables/useGlass', () => ({ useGlass: () => allowed }))

function glass(): WallpaperGlass {
  let result: WallpaperGlass | undefined
  mount(
    defineComponent(() => {
      result = useWallpaperGlass()
      return () => h('div')
    }),
  )
  return result as WallpaperGlass
}

describe('useWallpaperGlass', () => {
  it('stays solid until the wallpaper arrives', async () => {
    backdrop.value = null
    const panel = glass()

    expect(panel.classes.value).toEqual([])
    expect(panel.style.value).toEqual({})

    backdrop.value = { url: 'data:image/bmp;base64,AA', tone: 'light' }
    await nextTick()

    expect(panel.classes.value).toEqual(['flyout-panel--glass', 'flyout-panel--light'])
    expect(panel.style.value).toEqual({ '--backdrop': 'url(data:image/bmp;base64,AA)' })
  })

  it('stays solid while Windows turns glass off', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AA', tone: 'dark' }
    allowed.value = false

    expect(glass().classes.value).toEqual([])

    allowed.value = true
  })
})
