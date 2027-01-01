import { describe, expect, it } from 'vite-plus/test'

import { utf8TextToBase64 } from '@/utils/codec/format'

import { TOPK_INCREMENT_MAX, validateTopkItems } from './topk'

describe('validateTopkItems', () => {
  const value = utf8TextToBase64('alice')
  const item = (v: string, count: number | null = 1) => ({ value: v, count })

  it('合法批次通过', () => {
    expect(validateTopkItems([item(value), item(value, TOPK_INCREMENT_MAX)])).toBeNull()
  })

  it('拒绝空元素和 0 字节', () => {
    expect(validateTopkItems([])).toBe('required')
    expect(validateTopkItems([item(value), item('')])).toBe('required')
    expect(validateTopkItems([item(value), item(btoa('a\0b'))])).toBe('nul')
  })

  it('增量须为范围内的整数', () => {
    for (const count of [0, -1, 1.5, TOPK_INCREMENT_MAX + 1, null]) {
      expect(validateTopkItems([item(value), item(value, count)])).toBe('increment')
    }
  })

  it('非法 base64 不在前端抛异常，交给后端报错', () => {
    expect(validateTopkItems([item('!!!')])).toBeNull()
  })
})
