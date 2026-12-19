import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import { defineComponent, h } from 'vue'
import type { Battery } from '@/bindings/Battery'
import BatteryIcon from './BatteryIcon.vue'

function icon(percent: number, state: Partial<Battery> = {}) {
  return mount(BatteryIcon, {
    props: { battery: { percent, charging: false, plugged: false, ...state } },
  })
}

describe('BatteryIcon', () => {
  it('fills up with the charge', () => {
    const width = (percent: number) =>
      Number(icon(percent).get('.battery-icon__charge').attributes('width'))

    expect(width(0)).toBe(0)
    expect(width(50)).toBeCloseTo(6.5)
    expect(width(100)).toBe(13)
  })

  it('draws a bolt while charging', () => {
    const charging = icon(60, { charging: true, plugged: true })

    expect(charging.get('svg').attributes('data-state')).toBe('charging')
    expect(charging.findAll('path')).toHaveLength(2)
    expect(icon(60).findAll('path')).toHaveLength(0)
  })

  it('warns when it runs low', () => {
    expect(icon(15).get('svg').attributes('data-state')).toBe('low')
    expect(icon(15, { charging: true, plugged: true }).get('svg').attributes('data-state')).toBe(
      'charging',
    )
  })

  it('gives each icon on the page a mask of its own', () => {
    const battery: Battery = { percent: 40, charging: false, plugged: false }
    const page = defineComponent(() => () => [
      h(BatteryIcon, { battery }),
      h(BatteryIcon, { battery }),
    ])

    const masks = mount(page).findAll('mask')

    expect(masks[0]?.attributes('id')).not.toBe(masks[1]?.attributes('id'))
  })
})
