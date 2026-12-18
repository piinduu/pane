import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import VolumeIcon from './VolumeIcon.vue'

function waves(level: number, muted = false): string | undefined {
  return mount(VolumeIcon, { props: { level, muted } }).get('svg').attributes('data-waves')
}

describe('VolumeIcon', () => {
  it('draws one wave per third of the volume', () => {
    expect(waves(1)).toBe('1')
    expect(waves(33)).toBe('1')
    expect(waves(34)).toBe('2')
    expect(waves(66)).toBe('2')
    expect(waves(67)).toBe('3')
    expect(waves(100)).toBe('3')
  })

  it('crosses the speaker out when nothing comes out', () => {
    expect(waves(0)).toBe('0')
    expect(waves(80, true)).toBe('0')
  })
})
